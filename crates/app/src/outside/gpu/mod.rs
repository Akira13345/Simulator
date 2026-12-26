//! Drawing of the outside view by the graphics card.
//!
//! The sky, then the ships and the sea, with several samples per pixel and a
//! depth buffer. The result is then copied to the window.

mod nature;
mod shadows;

use std::ops::Range;

use eframe::egui::{self, PaintCallbackInfo, Rect};
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, RenderState, wgpu};
use sim::{Area, AreaKind};
use wgpu::util::DeviceExt;

use super::coast;
use super::models::{Material, Model};
use super::waves::{CASCADES, Sea};
use nature::Nature;
use shadows::Shadows;

pub const SHOWERS: usize = 8;
const SAMPLES: u32 = 4;
const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Pictures wider than this are drawn smaller, then enlarged.
const WIDEST: u32 = 2048;
/// Points of the net that carries the sea, then of a wake, across then along.
/// Same as in `sea.wgsl`.
const SEA_NET: [u32; 2] = [320, 288];
const WAKE_NET: [u32; 2] = [17, 81];

/// Mirrors `Scene` in `common.wgsl`, which explains each value.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Scene {
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub forward: [f32; 4],
    pub sun: [f32; 4],
    pub sun_colour: [f32; 4],
    pub zenith: [f32; 4],
    pub horizon: [f32; 4],
    pub water: [f32; 4],
    pub haze: [f32; 4],
    pub fan: [f32; 4],
    pub clouds: [f32; 4],
    /// Filled in just before the drawing.
    pub drift: [f32; 4],
    pub cascades: [[f32; 4]; CASCADES],
    pub groups: [[f32; 4]; 4],
    pub showers: [[f32; 4]; SHOWERS],
}

impl Scene {
    /// Size of a pixel on a ship at her nearest, in metres, or nothing when she
    /// is out of the view.
    fn pixel_on(&self, ship: &Ship, extent: &Extent) -> Option<f32> {
        let size = |v: [f32; 4]| v[..3].iter().map(|v| v * v).sum::<f32>().sqrt();
        let scale = size(ship.up).max(size(ship.right));
        let farthest = [0, 1, 2].map(|i| extent.limits[0][i].abs().max(extent.limits[1][i].abs()));
        let radius = farthest.iter().map(|v| v * v).sum::<f32>().sqrt() * scale;
        let place = [ship.right[3], ship.ahead[3], ship.up[3]];
        let along = |axis: [f32; 4]| (0..3).map(|i| axis[i] * place[i]).sum::<f32>();
        let ahead = along(self.forward);
        let margin = radius * (1.0 + self.right[3] * self.right[3]).sqrt();
        if ahead < -radius || along(self.right).abs() - ahead * self.right[3] > margin {
            return None;
        }
        let away = place.iter().map(|v| v * v).sum::<f32>().sqrt();
        Some((away - radius).max(1.0) * self.haze[1])
    }
}

/// Corner of a triangle of a ship.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub colour: [u8; 4],
    /// Material, part of the sky in sight, then size of the face.
    pub details: [u8; 4],
    /// Place on the face, in metres.
    pub place: [f32; 2],
}

impl Vertex {
    /// Corner of the land.
    pub fn ground(position: [f32; 3], normal: [f32; 3], colour: [u8; 4]) -> Self {
        Self {
            position,
            normal,
            colour,
            details: [Material::Ground as u8, 255, 0, 0],
            place: [0.0; 2],
        }
    }
}

/// Mirrors `Ship` in `ships.wgsl`, which explains each value.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Ship {
    pub right: [f32; 4],
    pub ahead: [f32; 4],
    pub up: [f32; 4],
    pub paint: [f32; 4],
    pub wake: [f32; 4],
    pub pace: [f32; 4],
}

/// Mirrors `Lamp` in `ships.wgsl`, which explains each value.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Lamp {
    pub at: [f32; 4],
    pub colour: [f32; 4],
}

/// Everything drawn over the sea.
#[derive(Clone, Debug, Default)]
pub struct Fleet {
    /// The vessels, then the day shapes.
    pub solids: Vec<(Model, Ship)>,
    /// Number of vessels at the start of `solids`: they leave a wake.
    pub vessels: usize,
    pub lamps: Vec<Lamp>,
    /// The land, and its place from the eyes.
    pub land: Option<(&'static Area, Ship)>,
}

/// Triangles thinner than this only show on ships that are close, in metres.
const THIN: f32 = 0.6;

/// Corners of a model in the buffer, and the space it fills.
struct Extent {
    /// What makes the outline.
    outline: Range<u32>,
    /// The outline, then the small parts.
    whole: Range<u32>,
    rails: Range<u32>,
    limits: [[f32; 3]; 2],
}

/// All the models one after the other in a single buffer.
struct Models {
    vertices: wgpu::Buffer,
    /// In the order of `Model::all`.
    extents: Vec<Extent>,
}

/// 0 for the outline, 1 for small parts, 2 for the rails.
fn rank(corners: &[Vertex; 3]) -> u8 {
    if corners[0].details[0] == Material::Rail as u8 {
        return 2;
    }
    let [a, b, c] = corners.map(|v| v.position);
    let side = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|i| b[i] - a[i]);
    let size = |v: [f32; 3]| v.iter().map(|v| v * v).sum::<f32>().sqrt();
    let (u, v) = (side(a, b), side(a, c));
    let twice_area = size([
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]);
    let longest = size(u).max(size(v)).max(size(side(b, c)));
    u8::from(twice_area < THIN * longest)
}

impl Models {
    fn new(device: &wgpu::Device) -> Self {
        let mut all: Vec<Vertex> = Vec::new();
        let extents = Model::all()
            .map(|model| {
                let corners = model.build();
                let mut limits = [[f32::MAX; 3], [f32::MIN; 3]];
                for vertex in &corners {
                    for (axis, &v) in vertex.position.iter().enumerate() {
                        limits[0][axis] = limits[0][axis].min(v);
                        limits[1][axis] = limits[1][axis].max(v);
                    }
                }
                let mut triangles = corners.as_chunks::<3>().0.to_vec();
                triangles.sort_by_key(rank);
                let start = all.len() as u32;
                let until =
                    |last: u8| start + 3 * triangles.partition_point(|t| rank(t) <= last) as u32;
                let ends = [until(0), until(1), until(2)];
                all.extend(triangles.as_flattened());
                Extent {
                    outline: start..ends[0],
                    whole: start..ends[1],
                    rails: ends[1]..ends[2],
                    limits,
                }
            })
            .collect();
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("outside models"),
            contents: bytemuck::cast_slice(&all),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Self { vertices, extents }
    }
}

/// Textures of the size of the view.
struct Canvas {
    size: [u32; 2],
    samples: wgpu::TextureView,
    depth: wgpu::TextureView,
    picture: wgpu::TextureView,
    copy: wgpu::BindGroup,
}

/// Triangles between the points of a net.
struct Net {
    corners: wgpu::Buffer,
    count: u32,
}

impl Net {
    fn new(device: &wgpu::Device, [across, along]: [u32; 2]) -> Self {
        let mut corners = Vec::new();
        for row in 0..along - 1 {
            for column in 0..across - 1 {
                let first = row * across + column;
                let next = first + across;
                corners.extend([first, first + 1, next, next, first + 1, next + 1]);
            }
        }
        Self {
            count: corners.len() as u32,
            corners: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("outside net"),
                contents: bytemuck::cast_slice(&corners),
                usage: wgpu::BufferUsages::INDEX,
            }),
        }
    }
}

struct Renderer {
    scene: wgpu::Buffer,
    nature: Nature,
    /// The scene and all that comes with it, for both pictures of the sky.
    bindings: [wgpu::BindGroup; 2],
    sky: wgpu::RenderPipeline,
    sea: wgpu::RenderPipeline,
    sea_net: Net,
    ships: wgpu::RenderPipeline,
    rails: wgpu::RenderPipeline,
    shadows: Shadows,
    wakes: wgpu::RenderPipeline,
    wake_net: Net,
    models: Models,
    /// The land last drawn, and its number of corners.
    land: Option<(AreaKind, wgpu::Buffer, u32)>,
    /// The ships in sight, rewritten for each picture.
    solids: wgpu::Buffer,
    lights: wgpu::RenderPipeline,
    lamps: wgpu::Buffer,
    rain: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    canvas: Option<Canvas>,
}

/// Prepares the shaders. Must run once before the view is drawn.
pub fn install(state: &RenderState) {
    let device = &state.device;
    let source = concat!(
        include_str!("../shaders/common.wgsl"),
        include_str!("../shaders/shade.wgsl"),
        include_str!("../shaders/air.wgsl"),
        include_str!("../shaders/sea.wgsl"),
        include_str!("../shaders/ships.wgsl")
    );
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("outside"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let scene = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("outside scene"),
        size: size_of::<Scene>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let nature = Nature::new(device, &state.queue);
    let shadows = Shadows::new(device, &shader);
    let layout = scene_layout(device);
    let bindings = nature.resources().map(|resources| {
        let all = std::iter::once(scene.as_entire_binding())
            .chain(resources)
            .chain(shadows.resources());
        let entries: Vec<_> = BINDINGS
            .into_iter()
            .zip(all)
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("outside"),
            layout: &layout,
            entries: &entries,
        })
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("outside"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let per_vertex = wgpu::VertexBufferLayout {
        array_stride: size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 9 => Uint8x4, 10 => Float32x2
        ],
    };
    let per_ship = wgpu::VertexBufferLayout {
        array_stride: size_of::<Ship>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            3 => Float32x4, 4 => Float32x4, 5 => Float32x4,
            6 => Float32x4, 7 => Float32x4, 8 => Float32x4
        ],
    };
    let per_lamp = wgpu::VertexBufferLayout {
        array_stride: size_of::<Lamp>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
    };
    let pipeline = |[vertex, fragment]: [&str; 2], buffers: &[_], blend, depth| {
        let (depth_write, depth_compare) = match depth {
            // The depth buffer holds the inverse of the distance.
            Depth::Solid => (true, wgpu::CompareFunction::Greater),
            Depth::Hidden => (false, wgpu::CompareFunction::Greater),
            Depth::Ignored => (false, wgpu::CompareFunction::Always),
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fragment),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOUR,
                    blend,
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(depth_compare),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                alpha_to_coverage_enabled: fragment == "rail_fragment",
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        })
    };
    let see_through = Some(wgpu::BlendState::ALPHA_BLENDING);
    let glowing = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
    let sky = pipeline(["full_vertex", "sky_fragment"], &[], None, Depth::Ignored);
    let sea = pipeline(["sea_vertex", "sea_fragment"], &[], None, Depth::Solid);
    let ships = pipeline(
        ["ship_vertex", "ship_fragment"],
        &[Some(per_vertex.clone()), Some(per_ship.clone())],
        None,
        Depth::Solid,
    );
    let rails = pipeline(
        ["ship_vertex", "rail_fragment"],
        &[Some(per_vertex), Some(per_ship.clone())],
        None,
        Depth::Solid,
    );
    let wakes = pipeline(
        ["wake_vertex", "sea_fragment"],
        &[Some(per_ship)],
        None,
        Depth::Solid,
    );
    let lights = pipeline(
        ["lamp_vertex", "lamp_fragment"],
        &[Some(per_lamp)],
        glowing,
        Depth::Hidden,
    );
    let rain = pipeline(
        ["full_vertex", "rain_fragment"],
        &[],
        see_through,
        Depth::Ignored,
    );
    let copy = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("outside copy"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("full_vertex"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("copy_fragment"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState::from(state.target_format))],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    let solids = list_buffer::<Ship>(device, 64);
    let lamps = list_buffer::<Lamp>(device, 256);
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("outside copy"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    state.renderer.write().callback_resources.insert(Renderer {
        scene,
        nature,
        bindings,
        sky,
        sea,
        sea_net: Net::new(device, SEA_NET),
        ships,
        rails,
        shadows,
        wakes,
        wake_net: Net::new(device, WAKE_NET),
        models: Models::new(device),
        land: None,
        solids,
        lights,
        lamps,
        rain,
        copy,
        sampler,
        canvas: None,
    });
}

/// How something uses the depth buffer.
#[derive(Clone, Copy)]
enum Depth {
    /// Hides what is behind.
    Solid,
    /// Is hidden, but hides nothing.
    Hidden,
    Ignored,
}

/// Numbers of the bindings in `common.wgsl`, `air.wgsl` and `shade.wgsl`.
const BINDINGS: [u32; 11] = [0, 1, 2, 3, 4, 5, 6, 7, 10, 11, 12];

/// The scene, then the resources given by `Nature` and by `Shadows`, in the
/// same order.
fn scene_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    use wgpu::TextureViewDimension::{D2, D2Array, D3};
    let texture = |dimension| wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: dimension,
        multisampled: false,
    };
    let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    let uniform = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let kinds = [
        uniform,
        texture(D2),
        texture(D3),
        sampler,
        texture(D2Array),
        texture(D2Array),
        texture(D2),
        sampler,
        uniform,
        wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Depth,
            view_dimension: D2Array,
            multisampled: false,
        },
        wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
    ];
    let entries: Vec<_> = BINDINGS
        .into_iter()
        .zip(kinds)
        .map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("outside"),
        entries: &entries,
    })
}

/// Buffer with room for a number of elements.
fn list_buffer<T>(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("outside list"),
        size: (count * size_of::<T>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Copies a list to a buffer, enlarged when needed.
fn write_list<T: bytemuck::Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &mut wgpu::Buffer,
    list: &[T],
) {
    let bytes: &[u8] = bytemuck::cast_slice(list);
    if bytes.len() as u64 > buffer.size() {
        *buffer = list_buffer::<T>(device, list.len().next_power_of_two());
    }
    queue.write_buffer(buffer, 0, bytes);
}

impl Renderer {
    fn canvas(&self, device: &wgpu::Device, size: [u32; 2]) -> Canvas {
        let texture = |label, [width, height]: [u32; 2], format, samples, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let copy = |pipeline: &wgpu::RenderPipeline, picture: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("outside copy"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: wgpu::BindingResource::TextureView(picture),
                    },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };
        let none = wgpu::TextureUsages::empty();
        let read = wgpu::TextureUsages::TEXTURE_BINDING;
        let picture = texture("outside picture", size, COLOUR, 1, read);
        Canvas {
            size,
            samples: texture("outside samples", size, COLOUR, SAMPLES, none),
            depth: texture("outside depth", size, DEPTH, SAMPLES, none),
            copy: copy(&self.copy, &picture),
            picture,
        }
    }
}

/// Size of the picture in pixels for a view of some size in points.
pub fn picture_size(rect: Rect, pixels_per_point: f32) -> [u32; 2] {
    let pixels = rect.size() * pixels_per_point;
    let shrink = (WIDEST as f32 / pixels.x).min(1.0);
    [pixels.x, pixels.y].map(|side| (side * shrink).round().max(1.0) as u32)
}

/// Shape that draws the view.
pub fn view(rect: Rect, scene: Scene, sea: Sea, fleet: Fleet) -> egui::Shape {
    let callback = View {
        rect,
        scene,
        sea,
        fleet,
    };
    egui::Shape::Callback(egui_wgpu::Callback::new_paint_callback(rect, callback))
}

struct View {
    rect: Rect,
    scene: Scene,
    sea: Sea,
    fleet: Fleet,
}

impl CallbackTrait for View {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(renderer) = resources.get_mut::<Renderer>() else {
            return Vec::new();
        };
        let size = picture_size(self.rect, screen.pixels_per_point);
        if renderer.canvas.as_ref().is_none_or(|c| c.size != size) {
            renderer.canvas = Some(renderer.canvas(device, size));
        }
        let fleet = &self.fleet;
        // The land comes last, after the ships.
        let ships = fleet.solids.iter().map(|(_, ship)| *ship);
        let mut solids: Vec<Ship> = ships.chain(fleet.land.map(|(_, ship)| ship)).collect();
        renderer.shadows.prepare(
            queue,
            encoder,
            &self.scene,
            fleet,
            &renderer.models,
            &mut solids,
        );
        if let Some((area, _)) = fleet.land
            && renderer.land.as_ref().is_none_or(|l| l.0 != area.kind)
        {
            let corners = coast::build(area);
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("outside land"),
                contents: bytemuck::cast_slice(&corners),
                usage: wgpu::BufferUsages::VERTEX,
            });
            renderer.land = Some((area.kind, buffer, corners.len() as u32));
        }
        write_list(device, queue, &mut renderer.solids, &solids);
        write_list(device, queue, &mut renderer.lamps, &fleet.lamps);
        let (shown, [east, north]) =
            renderer
                .nature
                .prepare(queue, encoder, &self.scene, &self.sea.waves);
        let mut scene = self.scene;
        scene.drift[..2].copy_from_slice(&[east, north]);
        queue.write_buffer(&renderer.scene, 0, bytemuck::bytes_of(&scene));

        let Some(canvas) = &renderer.canvas else {
            return Vec::new();
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("outside"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &canvas.samples,
                depth_slice: None,
                resolve_target: Some(&canvas.picture),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    // Only the averaged picture is needed afterwards.
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &canvas.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &renderer.bindings[shown], &[]);
        pass.set_pipeline(&renderer.sky);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&renderer.ships);
        pass.set_vertex_buffer(0, renderer.models.vertices.slice(..));
        pass.set_vertex_buffer(1, renderer.solids.slice(..));
        let mut railed = Vec::new();
        for (place, (model, ship)) in (0..).zip(&fleet.solids) {
            let extent = &renderer.models.extents[model.index()];
            let Some(pixel) = self.scene.pixel_on(ship, extent) else {
                continue;
            };
            let corners = if pixel < THIN {
                &extent.whole
            } else {
                &extent.outline
            };
            pass.draw(corners.clone(), place..place + 1);
            if pixel < THIN / 2.0 && !extent.rails.is_empty() {
                railed.push((extent.rails.clone(), place));
            }
        }
        if let (Some(_), Some((_, corners, count))) = (fleet.land, &renderer.land) {
            let place = fleet.solids.len() as u32;
            pass.set_vertex_buffer(0, corners.slice(..));
            pass.draw(0..*count, place..place + 1);
        }
        if !railed.is_empty() {
            pass.set_pipeline(&renderer.rails);
            pass.set_vertex_buffer(0, renderer.models.vertices.slice(..));
            for (corners, place) in railed {
                pass.draw(corners, place..place + 1);
            }
        }
        // The nearest water first: it hides what is behind.
        pass.set_pipeline(&renderer.wakes);
        pass.set_vertex_buffer(0, renderer.solids.slice(..));
        let net = &renderer.wake_net;
        pass.set_index_buffer(net.corners.slice(..), wgpu::IndexFormat::Uint32);
        for place in (0..)
            .zip(&solids[..fleet.vessels])
            .filter(|(_, s)| s.wake[2] > 0.05)
        {
            pass.draw_indexed(0..net.count, 0, place.0..place.0 + 1);
        }
        pass.set_pipeline(&renderer.sea);
        let net = &renderer.sea_net;
        pass.set_index_buffer(net.corners.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..net.count, 0, 0..1);
        if !fleet.lamps.is_empty() {
            pass.set_pipeline(&renderer.lights);
            pass.set_vertex_buffer(0, renderer.lamps.slice(..));
            pass.draw(0..6, 0..fleet.lamps.len() as u32);
        }
        if self.scene.horizon[3] > 0.0 {
            pass.set_pipeline(&renderer.rain);
            pass.draw(0..3, 0..1);
        }
        drop(pass);
        Vec::new()
    }

    fn paint(
        &self,
        _info: PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        let renderer = resources.get::<Renderer>();
        if let Some((renderer, canvas)) = renderer.and_then(|r| Some((r, r.canvas.as_ref()?))) {
            pass.set_pipeline(&renderer.copy);
            pass.set_bind_group(0, &canvas.copy, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
