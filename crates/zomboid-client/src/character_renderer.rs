//! First desktop Human rendering slice, separate from the tile painter.
//!
//! Original body geometry, UVs, texture and software skinning; world-isometric
//! projection from Core.DoPushIsoStuff. The desktop loads the shared tile/model
//! depth target; the isolated diagnostic path can still use private depth.
//! No clothing, hair, body masks, texture composition or per-square RGB lights.
use std::path::Path;
use wgpu::util::DeviceExt;
use zomboid_engine::org::lwjgl::util::vector::matrix4f::Matrix4f;
use zomboid_engine::zombie::core::skinnedmodel::model::{
    jassimp::imported_skinned_mesh::ImportedSkinnedMesh,
    software_skinning::skin_vertices,
    vertex_buffer_object::{VertexArray, VertexType},
};
use zomboid_engine::zombie::core::skinnedmodel::{
    animation::pose::SkeletonPose, model::skinning_data::SkinningData,
};
#[path = "equipment_visual.rs"]
pub mod equipment_visual;
use equipment_visual::{EquipmentVisual,EquipmentBinding};

/// Original HumanVisual.getSkinTexture name (including optional body-hair suffix).
/// ModelInstanceTextureCreator.java:170 resolves it to this exact path.
pub fn load_body_texture(root: &Path, skin_name: &str) -> Result<(Vec<u8>, u32, u32), String> {
    if skin_name.is_empty()
        || !skin_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!("invalid Human skin texture name {skin_name:?}"));
    }
    let path = root
        .join("media/textures/Body")
        .join(format!("{skin_name}.png"));
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    zomboid_content::atlas::decode_png(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Camera center is in the SAME world-pixel coordinates as the sprite shader;
/// position is the fractional world square coordinate (x,y,z), not screen pixels.
/// Pass AnimationPlayer.get_rendered_angle(), not the raw body angle.
#[derive(Clone, Copy, Debug)]
pub struct CharacterView {
    pub position: [f32; 3],
    pub rendered_angle: f32,
    pub camera_center: [f32; 2],
    pub zoom: f32,
    pub viewport: (u32, u32),
    pub ambient: f32,
    /// Shared IsoDepthHelper depth at the model origin. None for isolated diagnostics.
    pub square_depth: Option<f32>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CharacterUniform {
    clip_x: [f32; 4],
    clip_y: [f32; 4],
    clip_z: [f32; 4],
    // xyz = one approximate camera-facing light in model coordinates; w = ambient.
    light: [f32; 4],
}

// Core.java:446,2547-2593. The 1920-wide projection normalization cancels
// viewport width in world pixels. tileScale=2 matches scene::TILE_W=128.
fn core_scale() -> f32 {
    (2.0f64.sqrt() / 2.0 / 10.0) as f32 / 1.5
}

fn rotate_y(p: [f32; 3], angle: f32) -> [f32; 3] {
    let (s, c) = angle.sin_cos();
    [c * p[0] + s * p[2], p[1], -s * p[0] + c * p[2]]
}

fn rotate_x(p: [f32; 3], angle: f32) -> [f32; 3] {
    let (s, c) = angle.sin_cos();
    [p[0], c * p[1] - s * p[2], s * p[1] + c * p[2]]
}

fn camera_rotation(p: [f32; 3]) -> [f32; 3] {
    rotate_x(
        rotate_y(p, (std::f64::consts::PI * 3.0 / 4.0) as f32),
        (std::f64::consts::PI / 6.0) as f32,
    )
}

/// Apply the rightmost operations of original modelview in their exact order:
/// T(0,-.48,0), R_y(renderedAngle+pi), S(-1.5,1.5,1.5), camera rotations.
/// Translation of the character in the tile world is accounted for separately.
fn model_direction(p: [f32; 3], angle: f32) -> [f32; 3] {
    let r = rotate_y(p, angle + std::f32::consts::PI);
    camera_rotation([-1.5 * r[0], 1.5 * r[1], 1.5 * r[2]])
}

fn anchor_world_pixels(position: [f32; 3]) -> [f32; 2] {
    // Equivalent to camera_rotation([-x, z*2.44949, -y]) times
    // 1920*Core.scale, with Y inverted. Use the sprite constants exactly
    // to avoid drift at large world coordinates.
    use zomboid_scene::scene::{LEVEL_PX, TILE_H, TILE_W};
    [
        (position[0] - position[1]) * TILE_W as f32 * 0.5,
        (position[0] + position[1]) * TILE_H as f32 * 0.5 - position[2] * LEVEL_PX as f32,
    ]
}

fn uniforms(view: CharacterView) -> Result<CharacterUniform, String> {
    let (w, h) = view.viewport;
    if w == 0
        || h == 0
        || !view.zoom.is_finite()
        || view.zoom <= 0.0
        || !view.rendered_angle.is_finite()
        || !view.ambient.is_finite()
        || view
            .position
            .iter()
            .chain(view.camera_center.iter())
            .any(|x| !x.is_finite())
    {
        return Err("invalid character camera".into());
    }
    let anchor = anchor_world_pixels(view.position);
    let scale = core_scale();
    let px = 1920.0 * scale;
    let sx = 2.0 * view.zoom / w as f32;
    let sy = 2.0 * view.zoom / h as f32;
    let angle = view.rendered_angle;
    let x = model_direction([1.0, 0.0, 0.0], angle);
    let y = model_direction([0.0, 1.0, 0.0], angle);
    let z = model_direction([0.0, 0.0, 1.0], angle);
    let t = model_direction([0.0, -0.48, 0.0], angle);
    // PlayerCamera.calculateFixForJigglyModels compares the projected
    // model origin (including Core's -0.72 scaled model Y translation)
    // with the tile projection. FBORenderChunk offsets the entire world
    // by that difference and adjusts its chunk depth accordingly.
    // This client keeps the tile projection fixed, so subtract the common
    // model-origin translation instead; relative screen and depth are the
    // same. The isolated diagnostic preserves the former private view.
    let origin_shift = if view.square_depth.is_some() {
        [0.0; 3]
    } else {
        t
    };
    // ModelSlotRenderData.targetDepth subtracts the projected model origin.
    // Ortho near=-10, far=10, with WGPU depth [0,1].
    let depth = -scale / 20.0;
    Ok(CharacterUniform {
        clip_x: [
            x[0] * px * sx,
            y[0] * px * sx,
            z[0] * px * sx,
            (anchor[0] - view.camera_center[0] + origin_shift[0] * px) * sx,
        ],
        clip_y: [
            x[1] * px * sy,
            y[1] * px * sy,
            z[1] * px * sy,
            (view.camera_center[1] - anchor[1] + origin_shift[1] * px) * sy,
        ],
        clip_z: [
            x[2] * depth,
            y[2] * depth,
            z[2] * depth,
            view.square_depth.map_or(0.5 + t[2] * depth, |d| d - 1.0e-4),
        ],
        // A single diffuse term + ambient is an explicit lighting approximation.
        light: [
            x[2] / 1.5,
            y[2] / 1.5,
            z[2] / 1.5,
            view.ambient.clamp(0.0, 1.0),
        ],
    })
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
}

fn vertex_data(array: &VertexArray) -> Result<Vec<Vertex>, String> {
    if array.num_vertices <= 0
        || array.format.stride <= 0
        || i64::from(array.num_vertices) * i64::from(array.format.stride)
            != array.buffer.len() as i64
        || array.buffer.len() > i32::MAX as usize
    {
        return Err("invalid character vertex array size".into());
    }
    let element = |kind, bytes| {
        let i = array.format.index_of(kind);
        let e = array
            .format
            .elements
            .get(i as usize)
            .ok_or_else(|| format!("missing {kind:?}"))?;
        if e.byte_size < bytes || e.byte_offset < 0 || e.byte_offset > array.format.stride - bytes {
            return Err(format!("invalid {kind:?} layout"));
        }
        Ok(i as usize)
    };
    let p = element(VertexType::VertexArray, 12)?;
    let n = element(VertexType::NormalArray, 12)?;
    let uv = element(VertexType::TextureCoordArray, 8)?;
    let mut result = Vec::with_capacity(array.num_vertices as usize);
    for i in 0..array.num_vertices {
        let v = Vertex {
            position: std::array::from_fn(|k| array.get_element_float(i, p, k as i32)),
            normal: std::array::from_fn(|k| array.get_element_float(i, n, k as i32)),
            // ImportedSkinnedMesh already flips V (Java importer does likewise).
            // No second flip here.
            uv: std::array::from_fn(|k| array.get_element_float(i, uv, k as i32)),
        };
        if v.position
            .iter()
            .chain(v.normal.iter())
            .chain(v.uv.iter())
            .any(|f| !f.is_finite())
        {
            return Err(format!("non-finite character vertex {i}"));
        }
        result.push(v);
    }
    Ok(result)
}

fn rigid_vertices(source:&VertexArray,m:&Matrix4f)->Result<Vec<Vertex>,String> {
    let mut vertices=vertex_data(source)?;
    let transform=|v:[f32;3],w:f32|[
        m.m00*v[0]+m.m01*v[1]+m.m02*v[2]+m.m03*w,
        m.m10*v[0]+m.m11*v[1]+m.m12*v[2]+m.m13*w,
        m.m20*v[0]+m.m21*v[1]+m.m22*v[2]+m.m23*w,
    ];
    for v in &mut vertices {
        v.position=transform(v.position,1.);
        v.normal=transform(v.normal,0.);
        if v.position.iter().chain(v.normal.iter()).any(|n|!n.is_finite()){
            return Err("non-finite rigid equipment transform".into());
        }
    }
    Ok(vertices)
}

struct DepthTarget {
    size: (u32, u32),
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl DepthTarget {
    fn new(device: &wgpu::Device, size: (u32, u32)) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("character private depth"),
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
        let view = texture.create_view(&Default::default());
        Self {
            size,
            _texture: texture,
            view,
        }
    }
}

pub struct CharacterRenderer {
    source: VertexArray,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
    _texture: wgpu::Texture,
    depth: Option<DepthTarget>,
    equipment: Vec<(CharacterRenderer,EquipmentBinding)>,
}

impl CharacterRenderer {
    /// Bind mesh must match the palette's target skeleton. Human assets come
    /// from AnimationClips::skinned_mesh or the original body mesh loader;
    /// no generated replacement geometry or fallback texture.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        mesh: &ImportedSkinnedMesh,
        rgba: &[u8],
        texture_size: (u32, u32),
    ) -> Result<Self, String> {
        Self::new_mesh(device,queue,format,&mesh.vertices,&mesh.elements,rgba,texture_size)
    }

    fn new_mesh(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        source: &VertexArray,
        elements: &[i32],
        rgba: &[u8],
        texture_size: (u32,u32),
    )->Result<Self,String>{
        let (w, h) = texture_size;
        let expected = u64::from(w)
            .checked_mul(u64::from(h))
            .and_then(|n| n.checked_mul(4));
        if w == 0
            || h == 0
            || expected != Some(rgba.len() as u64)
            || w > device.limits().max_texture_dimension_2d
            || h > device.limits().max_texture_dimension_2d
        {
            return Err("invalid Human body texture".into());
        }
        let data = vertex_data(source)?;
        if elements.is_empty()
            || elements.len() % 3 != 0
            || elements.len() > u32::MAX as usize
            || elements.iter()
                .any(|&i| i < 0 || i as usize >= data.len())
        {
            return Err("invalid Human triangle indices".into());
        }
        let indices: Vec<u32> = elements.iter().map(|&i| i as u32).collect();
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("character dynamic vertices"),
            contents: bytemuck::cast_slice(&data),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("character triangles"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("character view"),
            size: std::mem::size_of::<CharacterUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let extent = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Human skin"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Match existing tile atlas's non-sRGB texture format.
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            extent,
        );
        let texture_view = texture.create_view(&Default::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Human skin sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("character layout"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("character bindings"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("character.wgsl"));
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("character pipeline layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Human skin render"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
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
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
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
            source: source.clone(),
            vertices,
            indices: index_buffer,
            index_count: indices.len() as u32,
            uniform,
            bind,
            pipeline,
            _texture: texture,
            depth: None,
            equipment:Vec::new(),
        })
    }

    /// Atomically replace GPU equipment resources after a real loadout change.
    /// A failed upload leaves the previously successful resources intact.
    pub fn set_equipment(&mut self,device:&wgpu::Device,queue:&wgpu::Queue,format:wgpu::TextureFormat,visuals:&[EquipmentVisual])->Result<(),String>{
        let mut equipment=Vec::with_capacity(visuals.len());
        for visual in visuals{
            let mesh=Self::new_mesh(device,queue,format,&visual.vertices,&visual.elements,&visual.rgba,visual.size)?;
            equipment.push((mesh,visual.binding.clone()));
        }
        self.equipment=equipment;
        Ok(())
    }

    /// Record one character after the world pass, before submit. The renderer
    /// has a single dynamic vertex and uniform buffer, so do not record multiple
    /// different characters using this same instance in one submission.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        palette: &[Matrix4f],
        view: CharacterView,
        shared_depth: Option<&wgpu::TextureView>,
    ) -> Result<(), String> {
        self.render_inner(device,queue,encoder,target,palette,view,shared_depth,None)
    }

    /// Body and equipment share the exact same camera and depth attachment.
    /// Rigid meshes use the model transform, not a skin-offset palette.
    pub fn render_equipped(
        &mut self,
        device:&wgpu::Device,
        queue:&wgpu::Queue,
        encoder:&mut wgpu::CommandEncoder,
        target:&wgpu::TextureView,
        palette:&[Matrix4f],
        view:CharacterView,
        shared_depth:Option<&wgpu::TextureView>,
        pose:&SkeletonPose,
        skinning:&SkinningData,
    )->Result<(),String>{
        self.render_inner(device,queue,encoder,target,palette,view,shared_depth,Some((pose,skinning)))
    }

    fn render_inner(
        &mut self,
        device:&wgpu::Device,
        queue:&wgpu::Queue,
        encoder:&mut wgpu::CommandEncoder,
        target:&wgpu::TextureView,
        palette:&[Matrix4f],
        view:CharacterView,
        shared_depth:Option<&wgpu::TextureView>,
        equipment_pose:Option<(&SkeletonPose,&SkinningData)>,
    )->Result<(),String>{
        let u = uniforms(view)?;
        let (w, h) = view.viewport;
        if w > device.limits().max_texture_dimension_2d
            || h > device.limits().max_texture_dimension_2d
        {
            return Err("character depth target exceeds device limits".into());
        }
        let skinned = skin_vertices(&self.source, palette)?;
        let data = vertex_data(&skinned)?;
        queue.write_buffer(&self.vertices, 0, bytemuck::cast_slice(&data));
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&u));
        if let Some((pose,skin))=equipment_pose {
            for (mesh,binding) in &self.equipment{
                let data=match binding {
                    EquipmentBinding::Rigid(binding)=>rigid_vertices(&mesh.source,&binding.matrix(pose,skin)?)?,
                    EquipmentBinding::Skinned(target)=>{
                        let palette=pose.skin_transforms(skin,target)?;
                        vertex_data(&skin_vertices(&mesh.source,&palette)?)?
                    }
                };
                queue.write_buffer(&mesh.vertices,0,bytemuck::cast_slice(&data));
                queue.write_buffer(&mesh.uniform,0,bytemuck::bytes_of(&u));
            }
        }
        if shared_depth.is_none() && self.depth.as_ref().is_none_or(|d| d.size != view.viewport) {
            self.depth = Some(DepthTarget::new(device, view.viewport));
        }
        let depth_view = shared_depth
            .or_else(|| self.depth.as_ref().map(|d| &d.view))
            .ok_or("missing character depth attachment")?;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Human character overlay"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: if shared_depth.is_some() {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(1.0)
                    },
                    // The subsequent FBO translucent pass loads the world/model
                    // depth again. Discard is only legal for our private target.
                    store: if shared_depth.is_some() {
                        wgpu::StoreOp::Store
                    } else {
                        wgpu::StoreOp::Discard
                    },
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.index_count, 0, 0..1);
        if equipment_pose.is_some(){
            for (mesh,_) in &self.equipment{
                pass.set_pipeline(&mesh.pipeline);
                pass.set_bind_group(0,&mesh.bind,&[]);
                pass.set_vertex_buffer(0,mesh.vertices.slice(..));
                pass.set_index_buffer(mesh.indices.slice(..),wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count,0,0..1);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.0001, "{a} != {b}");
    }
    fn view() -> CharacterView {
        CharacterView {
            position: [10.25, 20.5, 1.0],
            rendered_angle: 0.0,
            camera_center: [0.0, 0.0],
            zoom: 1.0,
            viewport: (1920, 1080),
            ambient: 1.0,
            square_depth: None,
        }
    }
    #[test]
    fn java_camera_tile_projection_matches_world_sprites() {
        let px = 1920.0 * core_scale();
        for p in [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.25, 0.5, 0.5]] {
            let r = camera_rotation([-p[0], p[2] * 2.44949, -p[1]]);
            let a = anchor_world_pixels(p);
            near(r[0] * px, a[0]);
            near(-r[1] * px, a[1]);
        }
    }
    #[test]
    fn offset_angle_zoom_and_camera_follow_original_order() {
        let mut v = view();
        v.camera_center = anchor_world_pixels(v.position);
        let a = uniforms(v).unwrap();
        // Origin offset -0.48 is independent of facing and below the anchor.
        near(a.clip_x[3], 0.0);
        near(
            a.clip_y[3],
            -0.48 * 1.5 * (std::f32::consts::PI / 6.0).cos() * 1920.0 * core_scale() * 2.0 / 1080.0,
        );
        v.rendered_angle = std::f32::consts::PI;
        let b = uniforms(v).unwrap();
        near(a.clip_x[0], -b.clip_x[0]);
        near(a.clip_y[2], -b.clip_y[2]);
        near(a.clip_y[3], b.clip_y[3]);
        v.zoom = 2.0;
        let c = uniforms(v).unwrap();
        near(c.clip_x[0], 2.0 * b.clip_x[0]);
        near(c.clip_y[3], 2.0 * b.clip_y[3]);
        assert_eq!(c.clip_z, b.clip_z);
        v.camera_center[0] += 32.0;
        near(uniforms(v).unwrap().clip_x[3], -32.0 * 4.0 / 1920.0);
    }
    #[test]
    fn shared_model_origin_matches_square_depth_minus_original_bias() {
        let mut v = view();
        v.square_depth = Some(0.24);
        let u = uniforms(v).unwrap();
        assert_eq!(u.clip_z[3], 0.24f32 - 1.0e-4);
        v.camera_center = anchor_world_pixels(v.position);
        let u = uniforms(v).unwrap();
        near(u.clip_x[3], 0.0);
        near(u.clip_y[3], 0.0);
    }

    #[test]
    fn private_depth_nearer_camera_is_smaller_and_invalid_view_rejected() {
        let mut v = view();
        let u = uniforms(v).unwrap();
        let d = [u.clip_z[0], u.clip_z[1], u.clip_z[2]];
        let n = u.light;
        let near_depth = u.clip_z[3] + d[0] * n[0] + d[1] * n[1] + d[2] * n[2];
        assert!(near_depth < u.clip_z[3]);
        assert!((0.0..1.0).contains(&near_depth));
        v.viewport.0 = 0;
        assert!(uniforms(v).is_err());
    }
}
