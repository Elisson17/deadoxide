//! The menu session's UI over the world scene (zombie.gameStates.IngameState.render: `IsoWorld.render` first, then
//! `UIManager.render` over it). The session's sprite list of each frame is rasterized as a layer
//! (`zomboid_scene::ui_raster::rasterize_layer`, premultiplied, at the core screen size) by the menu's flow and handed
//! here through a `SessionUiSlot`; this layer composites the latest one over the scene's frame, stretched to the
//! window as the menu draws its own frame.
use std::sync::{Arc, Mutex};

/// The latest UI frame of the session: `serial` grows with each new frame.
pub struct SessionUiFrame {
    pub serial: u64,
    pub width: u32,
    pub height: u32,
    /// premultiplied RGBA8, alpha = coverage
    pub rgba: Vec<u8>,
}

/// Shared between the menu's flow (writer) and the world scene (reader).
pub type SessionUiSlot = Arc<Mutex<Option<SessionUiFrame>>>;

const SHADER: &str = r"
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;
struct V { @builtin(position) p: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    let uv = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    return V(vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}
@fragment fn fs(v: V) -> @location(0) vec4<f32> { return textureSample(t, s, v.uv); }
";

struct Uploaded {
    tex: wgpu::Texture,
    bind: wgpu::BindGroup,
    size: (u32, u32),
    serial: u64,
}

pub struct SessionUiLayer {
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uploaded: Option<Uploaded>,
}

impl SessionUiLayer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> SessionUiLayer {
        // nearest, as the menu's own frame
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("session ui"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("session ui"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("session ui"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        // premultiplied over the scene: rgb + (1 - a) * scene
        let over = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("session ui"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: over,
                        alpha: over,
                    }),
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
        SessionUiLayer {
            pipeline,
            bgl,
            sampler,
            uploaded: None,
        }
    }

    /// Uploads the slot's frame when it is new, then draws the last one uploaded over `view`.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        slot: &SessionUiSlot,
    ) {
        if let Ok(guard) = slot.lock() {
            if let Some(f) = guard.as_ref() {
                let fresh = self.uploaded.as_ref().is_none_or(|u| u.serial != f.serial);
                if fresh
                    && f.rgba.len() == (f.width * f.height * 4) as usize
                    && f.width > 0
                    && f.height > 0
                {
                    self.upload(device, queue, f);
                }
            }
        }
        let Some(u) = &self.uploaded else {
            return;
        };
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("session ui"),
        });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("session ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &u.bind, &[]);
            pass.draw(0..4, 0..1);
        }
        queue.submit([enc.finish()]);
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, f: &SessionUiFrame) {
        let size = (f.width, f.height);
        if self.uploaded.as_ref().is_none_or(|u| u.size != size) {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("session ui"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let tv = tex.create_view(&Default::default());
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("session ui"),
                layout: &self.bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&tv),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.uploaded = Some(Uploaded {
                tex,
                bind,
                size,
                serial: f.serial,
            });
        }
        if let Some(u) = self.uploaded.as_mut() {
            queue.write_texture(
                u.tex.as_image_copy(),
                &f.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.0 * 4),
                    rows_per_image: Some(size.1),
                },
                wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
            );
            u.serial = f.serial;
        }
    }
}

/// What the world scene tells the session's UI each frame: the inputs of zombie.ui.Clock (GameTime, ClimateManager,
/// `UIManager.visibleAllUi` and the player's worn AlarmClock / AlarmClockClothing, what `Clock.resize` looks for).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IngameStatus {
    /// The world scene has a player and sets this
    pub valid: bool,
    pub ui_visible: bool,
    /// GameTime.getTimeOfDay / getDay / getMonth (0-based day and month)
    pub time_of_day: f32,
    pub day: i32,
    pub month: i32,
    /// ClimateManager.getAirTemperatureForCharacter(player, false)
    pub air_temperature: f32,
    pub worn_clock: Option<WornClock>,
}

/// A worn AlarmClock / AlarmClockClothing
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WornClock {
    /// `item.hasTag(ItemTag.DIGITAL)`
    pub digital: bool,
    pub alarm_set: bool,
    pub ringing: bool,
}

static STATUS: Mutex<IngameStatus> = Mutex::new(IngameStatus {
    valid: false,
    ui_visible: true,
    time_of_day: 0.0,
    day: 0,
    month: 0,
    air_temperature: 0.0,
    worn_clock: None,
});

pub fn set_status(s: IngameStatus) {
    if let Ok(mut g) = STATUS.lock() {
        *g = s;
    }
}

pub fn status() -> IngameStatus {
    STATUS.lock().map(|g| *g).unwrap_or_default()
}

/// What the world window's input gives the menu session (Mouse.update and GameKeyboard.update read the window's own
/// devices in the original; the world `App` owns the window here), and what the session's Lua left for the world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionInput {
    /// The cursor in window pixels, and the window's size
    pub cursor_px: (f64, f64),
    pub window: (u32, u32),
    pub buttons: [bool; 8],
    /// LWJGL key codes down
    pub keys: std::collections::BTreeSet<usize>,
    /// `UIManager.visibleAllUi` is false: the in-game menu (MainScreen) has the input
    pub menu_open: bool,
    /// GameTime.isGamePaused (SpeedControls' current speed is 0)
    pub paused: bool,
}

static INPUT: Mutex<Option<SessionInput>> = Mutex::new(None);

/// The game was left for the main menu: the next one starts with none of its player, input or status.
pub fn reset() {
    set_player(None);
    with_input(|i| *i = SessionInput::default());
    if let Ok(mut status) = STATUS.lock() {
        status.valid = false;
    }
}

/// Edits the shared input state.
pub fn with_input<R>(f: impl FnOnce(&mut SessionInput) -> R) -> Option<R> {
    let mut g = INPUT.lock().ok()?;
    Some(f(g.get_or_insert_with(Default::default)))
}

pub fn input() -> SessionInput {
    with_input(|i| i.clone()).unwrap_or_default()
}

/// The simulated player's state as the world scene left it after its last update (None without a player): the menu
/// session's IsoPlayer takes it over before its next frame (zomboid_engine::zombie::lua::session_player).
static PLAYER: Mutex<Option<zomboid_engine::zombie::lua::session_player::SimulatedPlayerState>> =
    Mutex::new(None);

pub fn set_player(p: Option<zomboid_engine::zombie::lua::session_player::SimulatedPlayerState>) {
    if let Ok(mut g) = PLAYER.lock() {
        *g = p;
    }
}

pub fn player() -> Option<zomboid_engine::zombie::lua::session_player::SimulatedPlayerState> {
    PLAYER.lock().ok().and_then(|g| g.clone())
}
