//! `wgpu` 2D instanced UI overlay renderer (colored/rounded rects + embedded bitmap font atlas).
use crate::font::{build_atlas_rgba, ATLAS_H, ATLAS_W};
use crate::hud::{build_hud, UiQuad};
use crate::UiState;
use zomboid_game::GameSnapshot;

const INITIAL_QUAD_CAPACITY: usize = 2048;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct UiUniform {
    viewport: [f32; 2],
    _pad: [f32; 2],
}

/// Alpha-blended 2D HUD overlay renderer backed by `wgpu`.
pub struct UiRenderer {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform_buf: wgpu::Buffer,
    font_tex: wgpu::Texture,
    font_uploaded: bool,
    instance_buf: wgpu::Buffer,
    instance_cap: usize,
}

impl UiRenderer {
    /// Create the UI overlay pipeline, uniform/instance buffers, and embedded bitmap font texture.
    ///
    /// The font atlas pixels are uploaded lazily on the first [`UiRenderer::draw`] call using the
    /// provided [`wgpu::Queue`].
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let font_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("zomboid_ui_font_atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_W,
                height: ATLAS_H,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let font_view = font_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let font_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("zomboid_ui_font_sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zomboid_ui_uniform"),
            size: std::mem::size_of::<UiUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let instance_buf = Self::create_instance_buffer(device, INITIAL_QUAD_CAPACITY);

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("zomboid_ui_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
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

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("zomboid_ui_bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&font_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&font_samp),
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::include_wgsl!("ui_shader.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("zomboid_ui_pipeline_layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });

        let attrs = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4
        ];

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("zomboid_ui_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<UiQuad>() as u64,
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
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        Self {
            pipeline,
            bind_group,
            uniform_buf,
            font_tex,
            font_uploaded: false,
            instance_buf,
            instance_cap: INITIAL_QUAD_CAPACITY,
        }
    }

    fn create_instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zomboid_ui_instances"),
            size: (capacity * std::mem::size_of::<UiQuad>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn ensure_font_uploaded(&mut self, queue: &wgpu::Queue) {
        if self.font_uploaded {
            return;
        }
        let rgba = build_atlas_rgba();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.font_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_W * 4),
                rows_per_image: Some(ATLAS_H),
            },
            wgpu::Extent3d {
                width: ATLAS_W,
                height: ATLAS_H,
                depth_or_array_layers: 1,
            },
        );
        self.font_uploaded = true;
    }

    /// Build and render the Project Zomboid HUD overlay onto `pass`.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'_>,
        viewport: (u32, u32),
        snap: &GameSnapshot,
        state: &UiState,
    ) {
        let dl = build_hud(viewport, snap, state);
        self.draw_quads(device, queue, pass, viewport, &dl.quads);
    }

    /// Render a pre-built slice of [`UiQuad`] instances onto `pass`.
    pub fn draw_quads(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'_>,
        viewport: (u32, u32),
        quads: &[UiQuad],
    ) {
        if quads.is_empty() || viewport.0 == 0 || viewport.1 == 0 {
            return;
        }
        self.ensure_font_uploaded(queue);

        if quads.len() > self.instance_cap {
            let new_cap = quads.len().next_power_of_two().max(INITIAL_QUAD_CAPACITY);
            self.instance_buf = Self::create_instance_buffer(device, new_cap);
            self.instance_cap = new_cap;
        }

        let uniform = UiUniform {
            viewport: [viewport.0 as f32, viewport.1 as f32],
            _pad: [0.0; 2],
        };
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniform));
        queue.write_buffer(&self.instance_buf, 0, bytemuck::cast_slice(quads));

        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.instance_buf.slice(..));
        pass.draw(0..4, 0..quads.len() as u32);
    }
}
