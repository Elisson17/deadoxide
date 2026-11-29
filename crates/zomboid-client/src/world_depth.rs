//! Shared tile/model depth, using installed original tile depth maps.
//! Direct rendering instead of the original chunk FBO cache; ordinary static
//! sprites only. The old color-only painter remains available for legacy shots.
use crate::{
    stream_gpu,
    tile_depth::{DepthAtlas, DepthPreset},
    Camera,
};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};
use wgpu::util::DeviceExt;
use zomboid_content::atlas::Sprite;
use zomboid_scene::scene::{Scene, SpriteDepthKind};

/// zombie.iso.IsoDepthHelper.getSquareDepthData and FBORenderLevels.calculateMinLevel.
pub fn square_depth(center: [f32; 2], p: [f32; 3]) -> f32 {
    let cx = (center[0] / 8.0).floor();
    let cy = (center[1] / 8.0).floor();
    let wx = (p[0] / 8.0).floor();
    let wy = (p[1] / 8.0).floor();
    let min_level = (p[2].floor() / 2.0).floor() * 2.0;
    let ix = (cx + 10.0 - wx) * 8.0;
    let iy = (cy + 10.0 - wy) * 8.0;
    let mut start = (ix + iy) / 8.0 / 40.0;
    start *= 0.46187335;
    start -= min_level * 0.0028867084;
    let xm = 8.0 - (p[0] - wx * 8.0);
    let ym = 8.0 - (p[1] - wy * 8.0);
    start + ((xm + ym) / 16.0 * 0.023093667 + (2.0 - (p[2] - min_level)) * 0.0028867084)
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Tile {
    rect: [f32; 4],
    uv: [f32; 4],
    layer: f32,
    square: [f32; 3],
    mode: u32,
}
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    center: [f32; 2],
    scale: [f32; 2],
    light: [f32; 4],
    origin: [f32; 2],
    pad: [f32; 2],
}

struct Band {
    buf: wgpu::Buffer,
    data: Vec<u8>,
    count: u32,
}
struct Target {
    size: (u32, u32),
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}
pub struct WorldDepth {
    loader: DepthAtlas,
    maps: Option<wgpu::Texture>,
    known: HashMap<String, (Sprite, SpriteDepthKind, bool)>,
    bands: BTreeMap<(i32, u8, i32), Band>,
    uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    layout: wgpu::BindGroupLayout,
    bind: Option<wgpu::BindGroup>,
    pipeline: wgpu::RenderPipeline,
    target: Option<Target>,
}

fn tex_layout(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}
fn array_view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}
fn sprite_key(s: &Sprite) -> (u32, u32, u32) {
    (s.layer, s.ax, s.ay)
}

fn preset(kind: SpriteDepthKind) -> Option<DepthPreset> {
    use SpriteDepthKind::*;
    Some(match kind {
        Floor => DepthPreset::Floor,
        WallN => DepthPreset::NWall,
        WallW => DepthPreset::WWall,
        WallNW => DepthPreset::NWWall,
        WallSE => DepthPreset::SEWall,
        NDoorFrame => DepthPreset::NDoorFrame,
        WDoorFrame => DepthPreset::WDoorFrame,
        Default => DepthPreset::WholeTile,
        Tree | WorldItem => return None,
    })
}
impl WorldDepth {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        root: &Path,
    ) -> Result<Self, String> {
        let loader = DepthAtlas::new(root)?;
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shared depth camera"),
            size: std::mem::size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("nearest tile depth"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tile depth bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex_layout(1),
                tex_layout(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("world_depth.wgsl"));
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("world shared depth"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attrs =
            wgpu::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32,3=>Float32x3,4=>Uint32];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("world shared depth"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Tile>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attrs,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self {
            loader,
            maps: None,
            known: HashMap::new(),
            bands: BTreeMap::new(),
            uniform,
            sampler,
            layout,
            bind: None,
            pipeline,
            target: None,
        })
    }

    /// Align depth texels with the color atlas. Reuse existing rectangles and
    /// GPU bands across streaming changes; repacks re-upload relocated sprites.
    pub fn sync(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        color: &wgpu::Texture,
        scene: &Scene,
    ) -> Result<(), String> {
        if scene.depth_kind.len() != scene.instances.len()
            || scene.meta.len() != scene.instances.len()
        {
            return Err("misaligned sprite depth metadata".into());
        }
        let atlas = &scene.atlas;
        let extent = color.size();
        if self.maps.as_ref().is_none_or(|t| t.size() != extent) {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("aligned R8 tile depth maps"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            if let Some(old) = self.maps.take() {
                let os = old.size();
                if os.width <= extent.width
                    && os.height <= extent.height
                    && os.depth_or_array_layers <= extent.depth_or_array_layers
                {
                    let mut enc = device.create_command_encoder(&Default::default());
                    enc.copy_texture_to_texture(old.as_image_copy(), tex.as_image_copy(), os);
                    queue.submit([enc.finish()]);
                } else {
                    self.known.clear();
                }
            }
            self.maps = Some(tex);
        }
        // A full snapshot may repack or remove names while retaining atlas
        // dimensions. Never trust a cached upload at a reused rectangle.
        self.known
            .retain(|name, (sprite, _, _)| atlas.sprites.get(name) == Some(sprite));
        let maps = self.maps.as_ref().ok_or("missing depth atlas")?;
        let key = |i: &zomboid_scene::scene::Instance| {
            (
                i.layer.round() as u32,
                (i.uv[0] * atlas.width as f32).round() as u32,
                (i.uv[1] * atlas.height as f32).round() as u32,
            )
        };
        let mut kinds = HashMap::new();
        for (i, k) in scene.instances.iter().zip(&scene.depth_kind) {
            kinds.entry(key(i)).or_insert(*k);
        }
        let mut names: Vec<_> = atlas
            .sprites
            .iter()
            .filter(|(_, s)| kinds.contains_key(&sprite_key(s)))
            .collect();
        names.sort_by_key(|(name, _)| name.as_str());
        let mut map_available = HashMap::new();
        let mut uploads = 0usize;
        let mut missing = 0usize;
        for (name, sprite) in names {
            let k = sprite_key(sprite);
            let kind = kinds[&k];
            let has = if let Some((old, old_kind, has)) = self
                .known
                .get(name)
                .filter(|(old, old_kind, _)| old == sprite && *old_kind == kind)
            {
                let _ = (old, old_kind);
                *has
            } else {
                let data = if let Some(p) = preset(kind) {
                    match self.loader.pixels(name, sprite)? {
                        Some(bytes) => Some(bytes),
                        None => self.loader.preset_pixels(sprite, p)?,
                    }
                } else {
                    None
                };
                let has = data.is_some();
                if let Some(bytes) = data {
                    let width = sprite.w as u32;
                    let height = sprite.h as u32;
                    if bytes.len() != width as usize * height as usize {
                        return Err(format!("invalid depth map size {name}"));
                    }
                    queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: maps,
                            mip_level: 0,
                            origin: wgpu::Origin3d {
                                x: sprite.ax,
                                y: sprite.ay,
                                z: sprite.layer,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        &bytes,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(width),
                            rows_per_image: Some(height),
                        },
                        wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                    );
                    uploads += 1;
                }
                self.known.insert(name.clone(), (*sprite, kind, has));
                has
            };
            if !has {
                missing += 1;
            }
            map_available.insert(k, has);
        }
        self.bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("world depth atlas"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&array_view(color)),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&array_view(maps)),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        }));
        let order = stream_gpu::painter_order(&scene.meta, &scene.floor_pass, true);
        let keys = order.iter().map(|(_, k)| *k).collect::<Vec<_>>();
        let mut next = BTreeMap::new();
        let mut scratch = Vec::new();
        for slice in stream_gpu::partition_bands(&keys) {
            scratch.clear();
            for &(i, _) in &order[slice.start..slice.end] {
                let v = scene.instances[i];
                let (x, y, z, _) = scene.meta[i];
                let mode = match scene.depth_kind[i] {
                    SpriteDepthKind::Tree => 2,
                    SpriteDepthKind::WorldItem => 3,
                    _ if map_available.get(&key(&v)).copied().unwrap_or(false) => 0,
                    _ => 1,
                };
                scratch.push(Tile {
                    rect: v.rect,
                    uv: v.uv,
                    layer: v.layer,
                    square: [x as f32, y as f32, z as f32],
                    mode,
                });
            }
            let bytes = bytemuck::cast_slice(&scratch);
            let k = (slice.z, slice.phase, slice.y_band);
            let band = if let Some(b) = self.bands.remove(&k).filter(|b| b.data == bytes) {
                b
            } else {
                Band {
                    buf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("shared depth band"),
                        contents: bytes,
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
                    data: bytes.to_vec(),
                    count: scratch.len() as u32,
                }
            };
            next.insert(k, band);
        }
        self.bands = next;
        log::debug!(
            "shared tile depth: {} new map rectangles, {} constant-depth sprites",
            uploads,
            missing
        );
        Ok(())
    }

    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        size: (u32, u32),
        cam: Camera,
        center: [f32; 2],
        max_z: i32,
        clear: [f64; 3],
    ) -> Result<&wgpu::TextureView, String> {
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shared world/model depth"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            self.target = Some(Target {
                size,
                view: tex.create_view(&Default::default()),
                _texture: tex,
            });
        }
        let target = &self
            .target
            .as_ref()
            .ok_or("missing world depth target")?
            .view;
        let bind = self.bind.as_ref().ok_or("missing world depth bindings")?;
        let u = Uniform {
            center: cam.center,
            scale: [
                2.0 * cam.zoom / size.0 as f32,
                2.0 * cam.zoom / size.1 as f32,
            ],
            light: [cam.ambient, 0., 0., 0.],
            origin: [(center[0] / 8.).floor(), (center[1] / 8.).floor()],
            pad: [0.; 2],
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&u));
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world depth tiles"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear[0],
                            g: clear[1],
                            b: clear[2],
                            a: 1.,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: target,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, bind, &[]);
            for (&(z, _, _), b) in &self.bands {
                if z > max_z {
                    break;
                }
                pass.set_vertex_buffer(0, b.buf.slice(..));
                pass.draw(0..4, 0..b.count);
            }
        }
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn depth_is_continuous_across_chunks_and_levels() {
        let c = [8303.5, 11689.5];
        let a = square_depth(c, [8303.875, 11689.5, 0.]);
        let b = square_depth(c, [8304.125, 11689.5, 0.]);
        assert!(a > b && (a - b - 0.25 * 0.023093667 / 16.).abs() < 1e-6);
        let p = [8303., 11689., 1.];
        let far = square_depth(c, p);
        let front = square_depth(c, [p[0] + 1., p[1] + 1., p[2] + 1.]);
        assert!((far - front - 0.0057734168).abs() < 1e-6);
        assert!((0.0..1.0).contains(&far));
    }
}
