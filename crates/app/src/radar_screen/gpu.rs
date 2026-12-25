//! Drawing of the radar picture by the graphics card.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, PaintCallbackInfo, Pos2};
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, RenderState, wgpu};
use radar::trails::{CELLS_PER_RADIUS, GRID};
use radar::{RANGE_BINS, SPOKES, Scanner, VIEW_RATIO};

/// What the shader needs to know; mirrors `Display` in `shader.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    centre: [f32; 2],
    radius: f32,
    top: f32,
    own: [f32; 2],
    view_ratio: f32,
    trail_cells: f32,
    trail_own: [f32; 2],
    trail_now: f32,
    trail_age: f32,
    sea: [f32; 4],
    faint: [f32; 4],
    bright: [f32; 4],
    trail: [f32; 4],
}

/// How the picture is placed on the display.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    /// Centre of the video circle, in points.
    pub centre: Pos2,
    /// Radius of the video circle, in points.
    pub radius: f32,
    /// Bearing at the top of the display.
    pub top: f32,
    /// Own ship from the centre in radii, right and up.
    pub own: [f32; 2],
    /// Own ship on the trail grid, in cells.
    pub trail_own: [f32; 2],
    /// Time stamp of the present time.
    pub trail_now: f32,
    /// Longest trail age shown, in time stamps.
    pub trail_age: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Colours {
    pub sea: egui::Color32,
    pub faint: egui::Color32,
    pub bright: egui::Color32,
    pub trail: egui::Color32,
}

/// Consecutive spokes to copy into the texture.
struct Rows {
    first: u32,
    pixels: Vec<u8>,
}

#[derive(Default)]
struct Queue {
    rows: Vec<Rows>,
    trails: Option<Vec<u16>>,
}

/// Data waiting for the next frame that is really drawn.
#[derive(Clone, Default)]
pub struct Uploads(Arc<Mutex<Queue>>);

impl Uploads {
    /// Queues what changed since the last call.
    pub fn collect(&self, scanner: &mut Scanner) {
        let mut queue = self.0.lock().expect("no thread panics with the queue");
        if scanner.trails.take_dirty() {
            queue.trails = Some(scanner.trails.stamps().to_vec());
        }
        for run in scanner.take_dirty() {
            let mut pixels = Vec::with_capacity(run.len() * RANGE_BINS);
            for spoke in run.clone() {
                pixels.extend_from_slice(scanner.spoke(spoke));
            }
            if run.len() == SPOKES {
                // A complete picture makes older rows useless.
                queue.rows.clear();
            }
            queue.rows.push(Rows {
                first: run.start as u32,
                pixels,
            });
        }
    }
}

struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    bindings: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    video: wgpu::Texture,
    trails: wgpu::Texture,
}

/// Prepares the shader. Must run once before the radar screen is drawn.
pub fn install(state: &RenderState) {
    let device = &state.device;
    let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
    let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("radar display"),
        size: size_of::<Uniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let texture = |label, width, height, format| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: extent(width, height),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    };
    let video = texture(
        "radar video",
        RANGE_BINS,
        SPOKES,
        wgpu::TextureFormat::R8Uint,
    );
    let trails = texture("radar trails", GRID, GRID, wgpu::TextureFormat::R16Uint);
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("radar picture"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: Default::default(),
            targets: &[Some(state.target_format.into())],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("radar picture"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(
                    &video.create_view(&wgpu::TextureViewDescriptor::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(
                    &trails.create_view(&wgpu::TextureViewDescriptor::default()),
                ),
            },
        ],
    });
    state.renderer.write().callback_resources.insert(Pipeline {
        pipeline,
        bindings,
        uniforms,
        video,
        trails,
    });
}

fn extent(width: usize, height: usize) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: width as u32,
        height: height as u32,
        depth_or_array_layers: 1,
    }
}

/// Copies complete rows of `width` elements into a texture.
fn write_rows(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    first: u32,
    data: &[u8],
    width: usize,
    element: usize,
) {
    let origin = wgpu::Origin3d {
        x: 0,
        y: first,
        z: 0,
    };
    let destination = wgpu::TexelCopyTextureInfo {
        texture,
        mip_level: 0,
        origin,
        aspect: wgpu::TextureAspect::All,
    };
    let stride = width * element;
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(stride as u32),
        rows_per_image: None,
    };
    let size = extent(width, data.len() / stride);
    queue.write_texture(destination, data, layout, size);
}

/// Shape that draws the picture inside the video circle.
pub fn picture(placement: Placement, colours: Colours, uploads: &Uploads) -> egui::Shape {
    let size = egui::Vec2::splat(2.0 * placement.radius);
    let rect = egui::Rect::from_center_size(placement.centre, size);
    let callback = Picture {
        placement,
        colours,
        uploads: uploads.clone(),
    };
    egui::Shape::Callback(egui_wgpu::Callback::new_paint_callback(rect, callback))
}

struct Picture {
    placement: Placement,
    colours: Colours,
    uploads: Uploads,
}

impl CallbackTrait for Picture {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(pipeline) = resources.get::<Pipeline>() else {
            return Vec::new();
        };
        let mut waiting = self
            .uploads
            .0
            .lock()
            .expect("no thread panics with the queue");
        for rows in waiting.rows.drain(..) {
            let video = &pipeline.video;
            write_rows(queue, video, rows.first, &rows.pixels, RANGE_BINS, 1);
        }
        if let Some(stamps) = waiting.trails.take() {
            let bytes = bytemuck::cast_slice(&stamps);
            write_rows(queue, &pipeline.trails, 0, bytes, GRID, 2);
        }

        let scale = screen.pixels_per_point;
        // The target holds gamma-encoded colours, like the rest of egui.
        let colour = |c: egui::Color32| c.to_array().map(|v| f32::from(v) / 255.0);
        let p = &self.placement;
        let uniforms = Uniforms {
            centre: [p.centre.x * scale, p.centre.y * scale],
            radius: p.radius * scale,
            top: p.top,
            own: p.own,
            view_ratio: VIEW_RATIO as f32,
            trail_cells: CELLS_PER_RADIUS as f32,
            trail_own: p.trail_own,
            trail_now: p.trail_now,
            trail_age: p.trail_age,
            sea: colour(self.colours.sea),
            faint: colour(self.colours.faint),
            bright: colour(self.colours.bright),
            trail: colour(self.colours.trail),
        };
        queue.write_buffer(&pipeline.uniforms, 0, bytemuck::bytes_of(&uniforms));
        Vec::new()
    }

    fn paint(
        &self,
        _info: PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        if let Some(pipeline) = resources.get::<Pipeline>() {
            pass.set_pipeline(&pipeline.pipeline);
            pass.set_bind_group(0, &pipeline.bindings, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
