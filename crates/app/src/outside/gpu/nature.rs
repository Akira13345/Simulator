//! What the graphics card works out before the view is drawn: patterns once,
//! waves for each picture, and the sky a few columns at a time.

use eframe::egui_wgpu::wgpu;
use wgpu::util::DeviceExt;

use super::Scene;
use crate::outside::CLOUD_TILE;
use crate::outside::waves::{CASCADES, PER_CASCADE, POINTS, Wave};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const PATTERN: u32 = 512;
const VOLUME: u32 = 96;
const SKY: [u32; 2] = [2560, 512];
/// The picture of the sky is ready after this many pictures of the view.
const SLICES: u32 = 32;
const GROUP: u32 = 8;

/// Texture with each of its smaller and smaller levels.
struct Levels {
    /// All the levels, to look things up.
    whole: wgpu::TextureView,
    /// The largest one, to draw on.
    first: wgpu::TextureView,
    /// What is needed to work out each level from the one before, and the
    /// groups of points it takes.
    shrink: Vec<(wgpu::BindGroup, [u32; 3])>,
}

impl Levels {
    fn new(
        device: &wgpu::Device,
        shrink: &wgpu::ComputePipeline,
        label: &str,
        [width, height, layers]: [u32; 3],
        flat: bool,
    ) -> Self {
        let count = width.min(height).ilog2() - 1;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: layers,
            },
            mip_level_count: count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let level = |level: u32| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let shrink = (1..count)
            .map(|i| {
                let bindings = bind(
                    device,
                    &shrink.get_bind_group_layout(0),
                    &[
                        wgpu::BindingResource::TextureView(&level(i - 1)),
                        wgpu::BindingResource::TextureView(&level(i)),
                    ],
                );
                let groups = [width >> i, height >> i].map(|side| side.div_ceil(GROUP));
                (bindings, [groups[0], groups[1], layers])
            })
            .collect();
        let dimension = if flat {
            wgpu::TextureViewDimension::D2
        } else {
            wgpu::TextureViewDimension::D2Array
        };
        Self {
            whole: texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(dimension),
                ..Default::default()
            }),
            first: level(0),
            shrink,
        }
    }

    fn shrink(&self, pass: &mut wgpu::ComputePass<'_>, pipeline: &wgpu::ComputePipeline) {
        pass.set_pipeline(pipeline);
        for (bindings, [x, y, z]) in &self.shrink {
            pass.set_bind_group(0, bindings, &[]);
            pass.dispatch_workgroups(*x, *y, *z);
        }
    }
}

/// Group of resources, numbered in order.
fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    resources: &[wgpu::BindingResource<'_>],
) -> wgpu::BindGroup {
    let entries: Vec<_> = (0..)
        .zip(resources)
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding,
            resource: resource.clone(),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("outside nature"),
        layout,
        entries: &entries,
    })
}

fn compute(
    device: &wgpu::Device,
    label: &str,
    source: &str,
    entry_point: &str,
) -> wgpu::ComputePipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: None,
        module: &module,
        entry_point: Some(entry_point),
        compilation_options: Default::default(),
        cache: None,
    })
}

pub struct Nature {
    shrink: wgpu::ComputePipeline,
    raise: wgpu::ComputePipeline,
    waves: wgpu::Buffer,
    wave_bindings: wgpu::BindGroup,
    shapes: Levels,
    slopes: Levels,
    pattern: Levels,
    volume: wgpu::TextureView,
    /// Repeats in all directions, and stays sharp at low angles.
    pub tiled: wgpu::Sampler,
    /// Repeats around the horizon.
    around: wgpu::Sampler,
    sky: Sky,
}

/// Two pictures of the sky: one is shown while the other is being drawn.
struct Sky {
    draw: wgpu::ComputePipeline,
    pictures: [Levels; 2],
    outputs: [wgpu::BindGroup; 2],
    /// The scene as it was when the picture was started.
    scene: wgpu::Buffer,
    scene_bindings: wgpu::BindGroup,
    slice: wgpu::Buffer,
    /// Which picture is shown, and the scene it was made from.
    shown: usize,
    made_from: Option<Scene>,
    /// Slices done of the other one, and its scene.
    progress: u32,
    next: Option<Scene>,
}

impl Nature {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let shrink = compute(
            device,
            "outside shrink",
            include_str!("../shaders/shrink.wgsl"),
            "shrink",
        );
        let levels = |label, size, flat| Levels::new(device, &shrink, label, size, flat);
        let waves_size = [POINTS, POINTS, CASCADES as u32];
        let shapes = levels("outside shapes", waves_size, false);
        let slopes = levels("outside slopes", waves_size, false);
        let pattern = levels("outside pattern", [PATTERN, PATTERN, 1], true);
        let volume = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("outside volume"),
                size: wgpu::Extent3d {
                    width: VOLUME,
                    height: VOLUME,
                    depth_or_array_layers: VOLUME,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let noise = include_str!("../shaders/noise.wgsl");
        let draw_pattern = compute(device, "outside pattern", noise, "draw_pattern");
        let draw_volume = compute(device, "outside volume", noise, "draw_volume");
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            let view = |view| wgpu::BindingResource::TextureView(view);
            pass.set_pipeline(&draw_pattern);
            let layout = draw_pattern.get_bind_group_layout(0);
            pass.set_bind_group(0, &bind(device, &layout, &[view(&pattern.first)]), &[]);
            pass.dispatch_workgroups(PATTERN / GROUP, PATTERN / GROUP, 1);
            pattern.shrink(&mut pass, &shrink);
            pass.set_pipeline(&draw_volume);
            let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("outside volume"),
                layout: &draw_volume.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 1,
                    resource: view(&volume),
                }],
            });
            pass.set_bind_group(0, &bindings, &[]);
            let groups = VOLUME / 4;
            pass.dispatch_workgroups(groups, groups, groups);
        }
        queue.submit([encoder.finish()]);

        let sampler = |label, up, anisotropy| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: up,
                address_mode_w: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: anisotropy,
                ..Default::default()
            })
        };
        let tiled = sampler("outside tiled", wgpu::AddressMode::Repeat, 4);
        let around = sampler("outside around", wgpu::AddressMode::ClampToEdge, 1);

        let raise = compute(
            device,
            "outside waves",
            include_str!("../shaders/waves.wgsl"),
            "raise",
        );
        let uniform = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let count = (CASCADES * PER_CASCADE * size_of::<Wave>()) as u64;
        let waves = uniform("outside waves", count);
        let wave_bindings = bind(
            device,
            &raise.get_bind_group_layout(0),
            &[
                waves.as_entire_binding(),
                wgpu::BindingResource::TextureView(&shapes.first),
                wgpu::BindingResource::TextureView(&slopes.first),
            ],
        );

        let source = concat!(
            include_str!("../shaders/common.wgsl"),
            include_str!("../shaders/clouds.wgsl")
        );
        let draw = compute(device, "outside sky", source, "draw_sky");
        let pictures = ["outside sky a", "outside sky b"]
            .map(|label| levels(label, [SKY[0], SKY[1], 1], true));
        let slice = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("outside slice"),
            contents: bytemuck::bytes_of(&[0u32; 4]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let outputs = [0, 1].map(|i: usize| {
            bind(
                device,
                &draw.get_bind_group_layout(1),
                &[
                    wgpu::BindingResource::TextureView(&pictures[i].first),
                    slice.as_entire_binding(),
                ],
            )
        });
        let scene = uniform("outside sky scene", size_of::<Scene>() as u64);
        let scene_bindings = bind(
            device,
            &draw.get_bind_group_layout(0),
            &[
                scene.as_entire_binding(),
                wgpu::BindingResource::TextureView(&pattern.whole),
                wgpu::BindingResource::TextureView(&volume),
                wgpu::BindingResource::Sampler(&tiled),
            ],
        );
        Self {
            shrink,
            raise,
            waves,
            wave_bindings,
            shapes,
            slopes,
            pattern,
            volume,
            tiled,
            around,
            sky: Sky {
                draw,
                pictures,
                outputs,
                scene,
                scene_bindings,
                slice,
                shown: 0,
                made_from: None,
                progress: 0,
                next: None,
            },
        }
    }

    /// What the drawing of the view needs after the scene, for each of the two
    /// pictures of the sky.
    pub fn resources(&self) -> [[wgpu::BindingResource<'_>; 7]; 2] {
        [0, 1].map(|i: usize| {
            let view = wgpu::BindingResource::TextureView;
            [
                view(&self.pattern.whole),
                view(&self.volume),
                wgpu::BindingResource::Sampler(&self.tiled),
                view(&self.shapes.whole),
                view(&self.slopes.whole),
                view(&self.sky.pictures[i].whole),
                wgpu::BindingResource::Sampler(&self.around),
            ]
        })
    }

    /// Works out the sea and part of the sky. Returns which picture of the sky
    /// to show, and how far the clouds have moved since it was drawn.
    pub fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        scene: &Scene,
        waves: &[Wave],
    ) -> (usize, [f32; 2]) {
        queue.write_buffer(&self.waves, 0, bytemuck::cast_slice(waves));
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.raise);
        pass.set_bind_group(0, &self.wave_bindings, &[]);
        // Each group works on blocks of four points.
        let groups = POINTS / (2 * GROUP);
        pass.dispatch_workgroups(groups, groups, CASCADES as u32);
        self.shapes.shrink(&mut pass, &self.shrink);
        self.slopes.shrink(&mut pass, &self.shrink);

        let sky = &mut self.sky;
        let is_right = sky.made_from.is_some_and(|made| is_close(&made, scene));
        if !is_right {
            sky.progress = 0;
        }
        if sky.progress == 0 {
            queue.write_buffer(&sky.scene, 0, bytemuck::bytes_of(scene));
            sky.next = Some(*scene);
        }
        let slices = if is_right { 1 } else { SLICES };
        let width = SKY[0] / SLICES;
        let start = [sky.progress * width, 0, 0, 0];
        queue.write_buffer(&sky.slice, 0, bytemuck::bytes_of(&start));
        let other = 1 - sky.shown;
        pass.set_pipeline(&sky.draw);
        pass.set_bind_group(0, &sky.scene_bindings, &[]);
        pass.set_bind_group(1, &sky.outputs[other], &[]);
        pass.dispatch_workgroups(slices * width / GROUP, SKY[1] / GROUP, 1);
        sky.progress += slices;
        if sky.progress >= SLICES {
            sky.pictures[other].shrink(&mut pass, &self.shrink);
            sky.shown = other;
            sky.made_from = sky.next.take();
            sky.progress = 0;
        }
        let moved = sky
            .made_from
            .map_or([0.0; 2], |made| movement(&made, scene));
        (sky.shown, moved)
    }
}

/// How far the eyes have moved under the clouds between two scenes.
fn movement(from: &Scene, to: &Scene) -> [f32; 2] {
    let tile = CLOUD_TILE as f32;
    [0, 1].map(|i| {
        let moved = to.clouds[i] - from.clouds[i];
        moved - tile * (moved / tile).round()
    })
}

/// Whether the sky drawn for a scene still suits another.
fn is_close(made: &Scene, now: &Scene) -> bool {
    let [east, north] = movement(made, now);
    let near = |a: f32, b: f32, part: f32| (a - b).abs() <= part * a.abs().max(b.abs());
    let same_light = (0..3).all(|i| {
        near(made.zenith[i], now.zenith[i], 0.03)
            && near(made.horizon[i], now.horizon[i], 0.03)
            && (made.sun[i] - now.sun[i]).abs() < 0.01
    });
    let same_rain = made.showers.iter().zip(&now.showers).all(|(a, b)| {
        (a[0] - b[0]).hypot(a[1] - b[1]) < 700.0 && near(a[2], b[2], 0.05) && near(a[3], b[3], 0.05)
    });
    east.hypot(north) < 500.0
        && same_light
        && same_rain
        && (made.sun_colour[3] - now.sun_colour[3]).abs() < 0.02
        && near(made.haze[0], now.haze[0], 0.05)
}
