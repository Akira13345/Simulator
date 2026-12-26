//! Shadows of own ship and of her nearest neighbours.
//!
//! Each ship is drawn as seen from the sun, on a map of her own that is kept
//! until she turns: only the maps that changed are drawn again.

use eframe::egui_wgpu::wgpu;
use wgpu::util::DeviceExt;

use super::{Fleet, Models, Scene, Ship, Vertex};
use crate::outside::models::Model;
use sim::VesselKind;

/// Same as in `shade.wgsl`.
const MAPS: usize = 4;
const SIZE: u32 = 2048;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth16Unorm;
/// Ships further than this have no shadow to be seen, in metres.
const SIGHT: f32 = 6000.0;
/// Turn after which a map is drawn again, in radians.
const TURN: f32 = 0.003;

type Rows = [[f32; 4]; 3];

/// Mirrors `Shadow` in `shade.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Shadow {
    board: Rows,
    water: Rows,
    axes: Rows,
    size: [f32; 4],
    paint: [f32; 4],
}

const NOTHING: Shadow = Shadow {
    board: NOWHERE,
    water: NOWHERE,
    axes: NOWHERE,
    size: [0.0; 4],
    paint: [0.0; 4],
};

/// Rows that send every place out of the map.
const NOWHERE: Rows = [[0.0, 0.0, 0.0, -1.0]; 3];

/// What a map shows: a model, and the sun as seen on board.
#[derive(Clone, Copy)]
struct Map {
    model: Model,
    sun: [f32; 3],
    board: Rows,
}

pub struct Shadows {
    maps: [Option<Map>; MAPS],
    layers: [wgpu::TextureView; MAPS],
    whole: wgpu::TextureView,
    uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    /// Rows of each map, given to the vertex shader.
    rows: wgpu::Buffer,
    pipeline: wgpu::RenderPipeline,
}

impl Shadows {
    pub fn new(device: &wgpu::Device, shader: &wgpu::ShaderModule) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("outside shadows"),
            size: wgpu::Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: MAPS as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let layers = std::array::from_fn(|layer| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer as u32,
                array_layer_count: Some(1),
                ..Default::default()
            })
        });
        let nothing = [NOTHING; MAPS];
        let per_vertex = wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3],
        };
        let per_map = wgpu::VertexBufferLayout {
            array_stride: size_of::<Rows>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                3 => Float32x4, 4 => Float32x4, 5 => Float32x4
            ],
        };
        Self {
            maps: [None; MAPS],
            layers,
            whole: texture.create_view(&Default::default()),
            uniform: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("outside shadows"),
                contents: bytemuck::cast_slice(&nothing),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            }),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("outside shadows"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                compare: Some(wgpu::CompareFunction::LessEqual),
                ..Default::default()
            }),
            rows: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("outside shadow rows"),
                size: (MAPS * size_of::<Rows>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            pipeline: device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("outside shadows"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("shadow_vertex"),
                    compilation_options: Default::default(),
                    buffers: &[Some(per_vertex), Some(per_map)],
                },
                fragment: None,
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            }),
        }
    }

    pub fn resources(&self) -> [wgpu::BindingResource<'_>; 3] {
        [
            self.uniform.as_entire_binding(),
            wgpu::BindingResource::TextureView(&self.whole),
            wgpu::BindingResource::Sampler(&self.sampler),
        ]
    }

    /// Draws the maps that changed, and tells the ships which one is theirs.
    pub fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        scene: &Scene,
        fleet: &Fleet,
        models: &Models,
        solids: &mut [Ship],
    ) {
        let mut shadows = [NOTHING; MAPS];
        let chosen = nearest(&fleet.solids[..fleet.vessels]);
        for (slot, place) in chosen.into_iter().enumerate() {
            let (model, ship) = fleet.solids[place];
            shadows[slot] = mirrored(model, &ship);
            if scene.sun[2] <= 0.0 {
                continue;
            }
            let sun = sun_on_board(scene, &ship);
            let extent = &models.extents[model.index()];
            let is_same = |map: &Map| {
                map.model == model && (0..3).all(|i| (map.sun[i] - sun[i]).abs() < TURN)
            };
            let map = match self.maps[slot] {
                Some(map) if is_same(&map) => map,
                _ => {
                    let board = rows(sun, extent.limits);
                    let offset = slot * size_of::<Rows>();
                    queue.write_buffer(&self.rows, offset as u64, bytemuck::bytes_of(&board));
                    self.draw(encoder, slot, models, extent.whole.clone());
                    Map { model, sun, board }
                }
            };
            self.maps[slot] = Some(map);
            shadows[slot].board = map.board;
            shadows[slot].water = from_eyes(map.board, &ship);
            solids[place].pace[1] = slot as f32 + 1.0;
        }
        queue.write_buffer(&self.uniform, 0, bytemuck::cast_slice(&shadows));
    }

    fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        slot: usize,
        models: &Models,
        corners: std::ops::Range<u32>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("outside shadows"),
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.layers[slot],
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, models.vertices.slice(..));
        pass.set_vertex_buffer(1, self.rows.slice(..));
        pass.draw(corners, slot as u32..slot as u32 + 1);
    }
}

/// Own ship, which comes first, then the vessels that look the largest.
fn nearest(vessels: &[(Model, Ship)]) -> Vec<usize> {
    let away = |ship: &Ship| ship.right[3].hypot(ship.ahead[3]);
    let mut others: Vec<(f32, usize)> = vessels
        .iter()
        .enumerate()
        .skip(1)
        .map(|(place, (_, ship))| (away(ship) / ship.wake[1].max(1.0), place))
        .filter(|&(_, place)| away(&vessels[place].1) < SIGHT)
        .collect();
    others.sort_by(|a, b| a.0.total_cmp(&b.0));
    let others = others.into_iter().map(|(_, place)| place);
    (0..vessels.len().min(1)).chain(others).take(MAPS).collect()
}

/// Direction of the sun from a ship. Her rolling is left out, or the map
/// would change all the time.
fn sun_on_board(scene: &Scene, ship: &Ship) -> [f32; 3] {
    let size = ship.ahead[0].hypot(ship.ahead[1]).max(1e-6);
    let (sin, cos) = (ship.ahead[0] / size, ship.ahead[1] / size);
    let [east, north, up, _] = scene.sun;
    [east * cos - north * sin, east * sin + north * cos, up]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Rows that turn a place on board into a place on the map, just large enough
/// for the ship.
fn rows(sun: [f32; 3], [low, high]: [[f32; 3]; 2]) -> Rows {
    let level = sun[0].hypot(sun[1]);
    let side = if level > 1e-4 {
        [sun[1] / level, -sun[0] / level, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let above = [
        side[1] * sun[2] - side[2] * sun[1],
        side[2] * sun[0] - side[0] * sun[2],
        side[0] * sun[1] - side[1] * sun[0],
    ];
    let deep = sun.map(|v| -v);
    [side, above, deep].map(|axis| {
        let ends = |pick: fn(f32, f32) -> f32| {
            (0..3)
                .map(|i| pick(axis[i] * low[i], axis[i] * high[i]))
                .sum::<f32>()
        };
        let (start, end) = (ends(f32::min), ends(f32::max));
        // A margin keeps the edge of the map clear.
        let margin = (end - start) * 0.01 + 0.5;
        let scale = 1.0 / (end - start + 2.0 * margin);
        let first = (margin - start) * scale;
        [axis[0] * scale, axis[1] * scale, axis[2] * scale, first]
    })
}

/// What the water needs to show the hull and the cargo upside down.
fn mirrored(model: Model, ship: &Ship) -> Shadow {
    let height = match model.kind() {
        Some(VesselKind::Container) => 26.0,
        Some(VesselKind::Ferry) => 23.0,
        Some(VesselKind::Cruise) => 44.0,
        Some(VesselKind::CarCarrier) => 32.0,
        Some(VesselKind::Gas) => 30.0,
        Some(VesselKind::Fishing) => 4.0,
        Some(VesselKind::Sailing) => 2.0,
        Some(VesselKind::Tug | VesselKind::Supply | VesselKind::Coaster) => 7.0,
        _ => 10.0,
    };
    let level = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];
    let [red, green, blue, _] = ship.paint.map(|c| c.powf(2.2));
    Shadow {
        axes: from_eyes(level, ship),
        size: [ship.wake[0], ship.wake[1] * 0.49, height, 0.0],
        paint: [red, green, blue, 0.0],
        ..NOTHING
    }
}

/// The same rows for places given from the eyes.
fn from_eyes(board: Rows, ship: &Ship) -> Rows {
    let axis = |v: [f32; 4]| [v[0], v[1], v[2]];
    let axes = [axis(ship.right), axis(ship.ahead), axis(ship.up)];
    let place = [ship.right[3], ship.ahead[3], ship.up[3]];
    board.map(|row| {
        let turned = [0, 1, 2].map(|i| (0..3).map(|k| row[k] * axes[k][i]).sum::<f32>());
        [turned[0], turned[1], turned[2], row[3] - dot(turned, place)]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(rows: Rows, [x, y, z]: [f32; 3]) -> [f32; 3] {
        rows.map(|r| r[0] * x + r[1] * y + r[2] * z + r[3])
    }

    #[test]
    fn the_map_holds_the_ship_and_what_is_nearer_the_sun_comes_first() {
        let limits = [[-20.0, -150.0, -3.0], [20.0, 150.0, 57.0]];
        for sun in [[0.6, 0.0, 0.8], [0.0, -0.995, 0.1], [0.0, 0.0, 1.0]] {
            let rows = rows(sun, limits);
            for x in [-20.0, 20.0] {
                for y in [-150.0, 150.0] {
                    for z in [-3.0, 57.0] {
                        let at = apply(rows, [x, y, z]);
                        assert!(at.iter().all(|v| (0.0..=1.0).contains(v)), "{at:?}");
                    }
                }
            }
            let towards = sun.map(|v| v * 10.0);
            assert!(apply(rows, towards)[2] < apply(rows, [0.0; 3])[2]);
        }
    }
}
