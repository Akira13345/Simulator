//! Drawing of the outside view by the graphics card.
//!
//! The scene is first drawn in a picture of its own, with several samples per
//! pixel and a depth buffer, then copied to the window.

use eframe::egui::{self, PaintCallbackInfo, Rect};
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, RenderState, wgpu};

use super::waves::WAVES;

pub const SHOWERS: usize = 8;
const SAMPLES: u32 = 4;
const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Pictures wider than this are drawn smaller, then enlarged.
const WIDEST: u32 = 2560;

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

/// Textures of the size of the view.
struct Canvas {
    size: [u32; 2],
    samples: wgpu::TextureView,
    depth: wgpu::TextureView,
    picture: wgpu::TextureView,
    copy: wgpu::BindGroup,
}

struct Renderer {
    scene: wgpu::Buffer,
    background: wgpu::RenderPipeline,
    background_bindings: wgpu::BindGroup,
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
    let background = full_screen(
        "outside background",
        "background_fragment",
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
        copy,
        sampler,
        canvas: None,
    });
}

impl Renderer {
    fn canvas(&self, device: &wgpu::Device, size: [u32; 2]) -> Canvas {
        let texture = |label, format, samples, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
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
        let none = wgpu::TextureUsages::empty();
        let read = wgpu::TextureUsages::TEXTURE_BINDING;
        let picture = texture("outside picture", COLOUR, 1, read);
        let copy = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("outside copy"),
            layout: &self.copy.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&picture),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        Canvas {
            size,
            samples: texture("outside samples", COLOUR, SAMPLES, none),
            depth: texture("outside depth", DEPTH, SAMPLES, none),
            picture,
            copy,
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
pub fn view(rect: Rect, scene: Scene) -> egui::Shape {
    let callback = View { rect, scene };
    egui::Shape::Callback(egui_wgpu::Callback::new_paint_callback(rect, callback))
}

struct View {
    rect: Rect,
    scene: Scene,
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
        let Some(canvas) = &renderer.canvas else {
            return Vec::new();
        };
        queue.write_buffer(&renderer.scene, 0, bytemuck::bytes_of(&self.scene));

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
        pass.set_pipeline(&renderer.background);
        pass.set_bind_group(0, &renderer.background_bindings, &[]);
        pass.draw(0..3, 0..1);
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
