//! Drawing of the outside view by the graphics card.
//!
//! The sea and the sky, slow to work out but without sharp edges, are drawn in
//! a small picture. It is enlarged behind the ships, drawn with several samples
//! per pixel and a depth buffer. The result is then copied to the window.

use std::ops::Range;

use eframe::egui::{self, PaintCallbackInfo, Rect};
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, RenderState, wgpu};
use sim::{Area, AreaKind};
use wgpu::util::DeviceExt;

use super::coast;
use super::models::Model;
use super::waves::WAVES;

pub const SHOWERS: usize = 8;
const SAMPLES: u32 = 4;
const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Pictures wider than this are drawn smaller, then enlarged.
const WIDEST: u32 = 2048;
/// Size of the picture of the sea and the sky, compared with the whole one.
const BACKDROP: f32 = 0.7;
/// Six corners for each of the pieces counted in `ships.wgsl`.
const WAKE_CORNERS: u32 = 6 * 32;

/// Mirrors `Scene` in `scene.wgsl`, which explains each value.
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
    pub drift: [f32; 4],
    pub showers: [[f32; 4]; SHOWERS],
    pub waves: [[f32; 4]; WAVES],
}

/// Corner of a triangle of a ship.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub colour: [u8; 4],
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

/// All the models one after the other in a single buffer.
struct Models {
    vertices: wgpu::Buffer,
    /// Corners of each model, in the order of `Model::ALL`.
    ranges: Vec<Range<u32>>,
}

impl Models {
    fn new(device: &wgpu::Device) -> Self {
        let mut all = Vec::new();
        let ranges = Model::ALL
            .map(|model| {
                let start = all.len() as u32;
                all.extend(model.build());
                start..all.len() as u32
            })
            .to_vec();
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("outside models"),
            contents: bytemuck::cast_slice(&all),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Self { vertices, ranges }
    }
}

/// Textures of the size of the view.
struct Canvas {
    size: [u32; 2],
    samples: wgpu::TextureView,
    depth: wgpu::TextureView,
    picture: wgpu::TextureView,
    copy: wgpu::BindGroup,
    backdrop: wgpu::TextureView,
    backdrop_copy: wgpu::BindGroup,
}

struct Renderer {
    scene: wgpu::Buffer,
    background: wgpu::RenderPipeline,
    background_bindings: wgpu::BindGroup,
    /// Puts the sea and the sky behind the ships.
    enlarge: wgpu::RenderPipeline,
    ships: wgpu::RenderPipeline,
    wakes: wgpu::RenderPipeline,
    ship_bindings: wgpu::BindGroup,
    models: Models,
    /// The land last drawn, and its number of corners.
    land: Option<(AreaKind, wgpu::Buffer, u32)>,
    /// The ships in sight, rewritten for each picture.
    solids: wgpu::Buffer,
    lights: wgpu::RenderPipeline,
    lamps: wgpu::Buffer,
    copy: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    canvas: Option<Canvas>,
}

/// Prepares the shaders. Must run once before the view is drawn.
pub fn install(state: &RenderState) {
    let device = &state.device;
    let shader = device.create_shader_module(wgpu::include_wgsl!("scene.wgsl"));
    let scene = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("outside scene"),
        size: size_of::<Scene>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let full_screen = |label, fragment, format, samples, depth| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("background_vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState::from(format))],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: depth,
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        })
    };
    let behind_everything = wgpu::DepthStencilState {
        format: DEPTH,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::Always),
        stencil: Default::default(),
        bias: Default::default(),
    };
    let background = full_screen("outside background", "background_fragment", COLOUR, 1, None);
    let enlarge = full_screen(
        "outside enlarge",
        "copy_fragment",
        COLOUR,
        SAMPLES,
        Some(behind_everything),
    );
    let copy = full_screen(
        "outside copy",
        "copy_fragment",
        state.target_format,
        1,
        None,
    );
    let background_bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("outside background"),
        layout: &background.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: scene.as_entire_binding(),
        }],
    });
    let source = concat!(include_str!("scene.wgsl"), include_str!("ships.wgsl"));
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("outside ships"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("outside ships"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("outside ships"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let per_vertex = wgpu::VertexBufferLayout {
        array_stride: size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4],
    };
    let per_ship = wgpu::VertexBufferLayout {
        array_stride: size_of::<Ship>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4
        ],
    };
    let in_depth = |label, [vertex, fragment]: [&str; 2], buffers: &[_], blend, solid| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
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
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(solid),
                // The depth buffer holds the inverse of the distance.
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        })
    };
    let ships = in_depth(
        "outside ships",
        ["ship_vertex", "ship_fragment"],
        &[Some(per_vertex), Some(per_ship.clone())],
        None,
        true,
    );
    let wakes = in_depth(
        "outside wakes",
        ["wake_vertex", "wake_fragment"],
        &[Some(per_ship)],
        Some(wgpu::BlendState::ALPHA_BLENDING),
        false,
    );
    let ship_bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("outside ships"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: scene.as_entire_binding(),
        }],
    });
    let per_lamp = wgpu::VertexBufferLayout {
        array_stride: size_of::<Lamp>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
    };
    let lights = in_depth(
        "outside lights",
        ["lamp_vertex", "lamp_fragment"],
        &[Some(per_lamp)],
        Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        false,
    );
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
        background,
        background_bindings,
        enlarge,
        ships,
        wakes,
        ship_bindings,
        models: Models::new(device),
        land: None,
        solids,
        lights,
        lamps,
        copy,
        sampler,
        canvas: None,
    });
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
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(picture),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };
        let none = wgpu::TextureUsages::empty();
        let read = wgpu::TextureUsages::TEXTURE_BINDING;
        let small = size.map(|side| (side as f32 * BACKDROP).ceil() as u32);
        let picture = texture("outside picture", size, COLOUR, 1, read);
        let backdrop = texture("outside backdrop", small, COLOUR, 1, read);
        Canvas {
            size,
            samples: texture("outside samples", size, COLOUR, SAMPLES, none),
            depth: texture("outside depth", size, DEPTH, SAMPLES, none),
            copy: copy(&self.copy, &picture),
            picture,
            backdrop_copy: copy(&self.enlarge, &backdrop),
            backdrop,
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
pub fn view(rect: Rect, scene: Scene, fleet: Fleet) -> egui::Shape {
    let callback = View { rect, scene, fleet };
    egui::Shape::Callback(egui_wgpu::Callback::new_paint_callback(rect, callback))
}

struct View {
    rect: Rect,
    scene: Scene,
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
        let solids: Vec<Ship> = ships.chain(fleet.land.map(|(_, ship)| ship)).collect();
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
        let Some(canvas) = &renderer.canvas else {
            return Vec::new();
        };
        queue.write_buffer(&renderer.scene, 0, bytemuck::bytes_of(&self.scene));

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("outside backdrop"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &canvas.backdrop,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&renderer.background);
        pass.set_bind_group(0, &renderer.background_bindings, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);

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
        pass.set_pipeline(&renderer.enlarge);
        pass.set_bind_group(0, &canvas.backdrop_copy, &[]);
        pass.draw(0..3, 0..1);
        pass.set_bind_group(0, &renderer.ship_bindings, &[]);
        pass.set_pipeline(&renderer.ships);
        pass.set_vertex_buffer(0, renderer.models.vertices.slice(..));
        pass.set_vertex_buffer(1, renderer.solids.slice(..));
        for (place, (model, _)) in (0..).zip(&fleet.solids) {
            let corners = renderer.models.ranges[model.index()].clone();
            pass.draw(corners, place..place + 1);
        }
        if let (Some(_), Some((_, corners, count))) = (fleet.land, &renderer.land) {
            let place = fleet.solids.len() as u32;
            pass.set_vertex_buffer(0, corners.slice(..));
            pass.draw(0..*count, place..place + 1);
        }
        pass.set_pipeline(&renderer.wakes);
        pass.set_vertex_buffer(0, renderer.solids.slice(..));
        pass.draw(0..WAKE_CORNERS, 0..fleet.vessels as u32);
        if !fleet.lamps.is_empty() {
            pass.set_pipeline(&renderer.lights);
            pass.set_vertex_buffer(0, renderer.lamps.slice(..));
            pass.draw(0..6, 0..fleet.lamps.len() as u32);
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
