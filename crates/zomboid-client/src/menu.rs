//! `zomboid-client <root> --menu [--cachedir <dir>] [--shot out.png [--logo] [--hover x y] [--click x y] [--frames n]] [--video-frame n] [--loading]`: the ported main
//! menu in a window, after the TISLogoState's logos (a click, Enter, Space or Escape skips them; `--loading` goes straight to the
//! loading screen, see zomboid_engine::zombie::lua::loading_host; a shot skips them with
//! a click unless `--logo` is given, then `--frames n` counts logo frames). Each
//! redraw runs one frame of the port (zomboid_engine::zombie::lua::client_boot::MenuSession: UIManager.render over
//! the game's own Lua UI), rasterizes its sprites (zomboid_scene::ui_raster) at the original's default 1280x720
//! screen and shows the image scaled to the window. `--shot` writes a frame and exits (no window): the first one, or
//! after the cursor moved to `--hover x y` (one frame), or after a left click at `--click x y` (move, press and
//! release frames, then one more), in frame pixels; `--frames n` runs n more frames before writing (the menu's
//! fades run per frame); with both `--click` and `--hover`, the cursor then moves to the hover point for n more frames.
//! When the loading screen is clicked through after a load that read a player (Continue on a save), the session goes on
//! into the IngameState (zomboid_engine::zombie::lua::ingame_host) and the same window, in the same event loop, shows the
//! world scene `run`'s builder makes on that save; each world frame also runs one frame of the session (the
//! IngameState's update and render). The session's UI is not drawn over the world yet.
use std::sync::Arc;

use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};
use zomboid_engine::zombie::lua::client_boot::MenuSession;

use zomboid_scene::ui_raster::{rasterize_layer, rasterize_with_overlays, ImageCache};

use crate::menu_avatar::MenuAvatarSystem;
use crate::session_ui::{SessionUiFrame, SessionUiSlot};

/// Core's screen size with no options.ini (what the oracles ran at).
const W: u32 = 1280;
const H: u32 = 720;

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

struct Live {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    tex: wgpu::Texture,
}

struct App {
    session: MenuSession,
    cache: ImageCache,
    live: Option<Live>,
    /// The cursor in frame pixels and the button states (winit's left, right, middle, back, forward)
    cursor: (i32, i32),
    buttons: [bool; 8],
    /// The keys held, as LWJGL key codes
    keys: std::collections::BTreeSet<usize>,
    start: std::time::Instant,
    /// UIManager.uiUpdateTimeMS: the last 100 ms UI tick
    last_tick_ms: i64,
    /// The menu video frame last copied into the cache
    video_serial: u64,
    /// The session's draw list last rasterized as the world's UI layer
    last_ui: Vec<zomboid_engine::zombie::core::textures::texture_draw::TextureDraw>,
    avatar_previews: MenuAvatarSystem,
    avatar_preview_error_reported: bool,
    /// `--auto-click`: press the left button as soon as the loading screen shows "click to start"
    auto_click: bool,
}

impl App {
    /// The pixels of the animated textures the frame just made (GameLoadingState's walking man: AnimatedTexture's frame
    /// Textures) into the rasterizer's cache, as the TextureIDs' glTexImage2D does.
    fn upload_animated(&mut self) {
        for u in self.session.take_animated_uploads() {
            self.cache.set_rgba(&u.path, &u.rgba, u.width, u.height);
        }
    }

    /// One port frame under the world scene: the IngameState's update and render (a UI tick every 100 ms), with no
    /// input (the world window's events go to the scene). Its sprites become the UI layer over the world, rasterized
    /// only when the draw list changed (None: the same as the last one).
    fn tick(&mut self) -> anyhow::Result<Option<Vec<u8>>> {
        let now = self.start.elapsed().as_millis() as i64;
        let do_tick = now - self.last_tick_ms >= 100;
        if do_tick {
            self.last_tick_ms = now;
        }
        self.session
            .mouse(self.cursor.0, self.cursor.1, [false; 8], now);
        self.session.keyboard(&[]);
        drop(
            self.session
                .frame(do_tick)
                .map_err(|e| anyhow::anyhow!(e))?,
        );
        self.upload_animated();
        // SoundManager.Update (once per GameWindow frame): the music with the session's music state
        let sm = self.session.loading.sound;
        crate::sound::with(|s| {
            s.menu_driven = true;
            s.update_music(&sm);
        });
        for e in self.session.boot_errors.drain(..) {
            eprintln!("ingame (not ported yet): {e}");
        }
        let sprites = self.session.sprites();
        let draws = &sprites.sprite[..sprites.num_sprites];
        if draws == self.last_ui.as_slice() {
            return Ok(None);
        }
        self.last_ui = draws.to_vec();
        Ok(Some(rasterize_layer(
            &sprites,
            W as usize,
            H as usize,
            &mut self.cache,
        )))
    }

    /// One port frame as RGBA8: Mouse.update with this window's input, then the frame (a UI tick every 100 ms, as
    /// UIManager.update's doTick).
    fn frame(&mut self) -> anyhow::Result<Vec<u8>> {
        let now = self.start.elapsed().as_millis() as i64;
        let do_tick = now - self.last_tick_ms >= 100;
        if do_tick {
            self.last_tick_ms = now;
        }
        if self.auto_click && self.session.loading.game.showed_click_to_skip {
            if !self.buttons[0] {
                eprintln!("[start-phase] auto-click on \"click to start\" at {now} ms");
            }
            self.buttons[0] = true;
        }
        self.session
            .mouse(self.cursor.0, self.cursor.1, self.buttons, now);
        self.session
            .keyboard(&self.keys.iter().copied().collect::<Vec<_>>());
        drop(
            self.session
                .frame(do_tick)
                .map_err(|e| anyhow::anyhow!(e))?,
        );
        self.upload_animated();
        // SoundManager.Update (once per GameWindow frame): the music with the session's music state
        let sm = self.session.loading.sound;
        crate::sound::with(|s| {
            s.menu_driven = true;
            s.update_music(&sm);
        });
        // VideoTexture.RenderFrame's glTexImage2D: the menu video's new frame into its TextureID
        if let Some(v) = self.session.video() {
            if v.serial != self.video_serial && !v.rgba.is_empty() {
                let t = v.texture.borrow();
                self.cache
                    .set_rgba(&t.data_path, &v.rgba, t.width as usize, t.height as usize);
                self.video_serial = v.serial;
            }
        }
        let preview_result = match self.live.as_ref() {
            Some(live) => {
                self.avatar_previews
                    .render_with_device(&self.session, &live.device, &live.queue)
            }
            None => self.avatar_previews.render_headless(&self.session),
        };
        let overlays = preview_result.unwrap_or_else(|error| {
            if !self.avatar_preview_error_reported {
                eprintln!("menu avatar: {error}");
                self.avatar_preview_error_reported = true;
            }
            Vec::new()
        });
        let rgba = rasterize_with_overlays(
            &self.session.sprites(),
            W as usize,
            H as usize,
            &mut self.cache,
            &overlays,
        );
        for e in self.session.boot_errors.drain(..) {
            eprintln!("boot (not ported yet): {e}");
        }
        Ok(rgba)
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.live.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("zomboid-rs: main menu (port)")
            .with_inner_size(winit::dpi::PhysicalSize::new(W, H));
        let window = Arc::new(el.create_window(attrs).expect("window"));
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone()).expect("surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .expect("adapter");
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .expect("device");
        let caps = surface.get_capabilities(&adapter);
        // non-sRGB: the rasterized bytes pass through unchanged
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let sz = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: sz.width.max(1),
            height: sz.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: Default::default(),
        };
        surface.configure(&device, &config);
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("menu"),
            size: wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let samp = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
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
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&samp),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("menu"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("menu"),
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
                    blend: None,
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
        self.live = Some(Live {
            window,
            surface,
            config,
            instance,
            adapter,
            device,
            queue,
            pipeline,
            bind,
            tex,
        });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(l) = &self.live {
                    let sz = l.window.inner_size();
                    self.cursor = (
                        (position.x * f64::from(W) / f64::from(sz.width.max(1))) as i32,
                        (position.y * f64::from(H) / f64::from(sz.height.max(1))) as i32,
                    );
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                use winit::event::MouseButton as B;
                let i = match button {
                    B::Left => 0,
                    B::Right => 1,
                    B::Middle => 2,
                    B::Back => 3,
                    B::Forward => 4,
                    B::Other(n) => usize::from(n).min(7),
                };
                self.buttons[i] = state.is_pressed();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let winit::keyboard::PhysicalKey::Code(c) = event.physical_key {
                    let k =
                        zomboid_engine::org::lwjglx::input::key_codes::to_lwjgl_key(glfw_key(c));
                    if k > 0 {
                        if event.state.is_pressed() {
                            self.keys.insert(k as usize);
                        } else {
                            self.keys.remove(&(k as usize));
                        }
                    }
                }
            }
            WindowEvent::Resized(sz) => {
                if let Some(l) = &mut self.live {
                    l.config.width = sz.width.max(1);
                    l.config.height = sz.height.max(1);
                    l.surface.configure(&l.device, &l.config);
                }
            }
            WindowEvent::RedrawRequested => {
                let rgba = match self.frame() {
                    Ok(p) => p,
                    Err(e) => {
                        eprintln!("frame: {e}");
                        el.exit();
                        return;
                    }
                };
                // the loading screen was clicked through: the world scene takes over this window (`Flow`)
                if self.session.world_start.is_some() {
                    return;
                }
                let Some(l) = &mut self.live else { return };
                l.queue.write_texture(
                    l.tex.as_image_copy(),
                    &rgba,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(W * 4),
                        rows_per_image: Some(H),
                    },
                    wgpu::Extent3d {
                        width: W,
                        height: H,
                        depth_or_array_layers: 1,
                    },
                );
                use wgpu::CurrentSurfaceTexture as T;
                match l.surface.get_current_texture() {
                    T::Success(f) | T::Suboptimal(f) => {
                        let view = f.texture.create_view(&Default::default());
                        let mut enc = l.device.create_command_encoder(&Default::default());
                        {
                            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                                label: None,
                                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                    view: &view,
                                    depth_slice: None,
                                    resolve_target: None,
                                    ops: wgpu::Operations {
                                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                        store: wgpu::StoreOp::Store,
                                    },
                                })],
                                depth_stencil_attachment: None,
                                timestamp_writes: None,
                                occlusion_query_set: None,
                                multiview_mask: None,
                            });
                            pass.set_pipeline(&l.pipeline);
                            pass.set_bind_group(0, &l.bind, &[]);
                            pass.draw(0..4, 0..1);
                        }
                        l.queue.submit([enc.finish()]);
                        l.queue.present(f);
                    }
                    T::Outdated | T::Lost => l.surface.configure(&l.device, &l.config),
                    _ => {}
                }
                l.window.request_redraw();
            }
            _ => {}
        }
    }
}

/// The menu window's GPU, which the world scene's renderer is made on before the click (the menu's surface format
/// is the one the scene's surface takes: the same non-sRGB rule on the same adapter and window).
pub struct MenuGpu<'a> {
    pub instance: &'a wgpu::Instance,
    pub adapter: &'a wgpu::Adapter,
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub format: wgpu::TextureFormat,
    /// the window's size in pixels
    pub size: (u32, u32),
}

/// One stage of making the world scene for the start under the loading screen, before "click to start"; true once
/// it is made (main.rs prepare_world_step).
pub type WorldPreparer<'a> = dyn FnMut(
        &zomboid_engine::zombie::lua::world_init_host::WorldStart,
        &MenuSession,
        &MenuGpu<'_>,
    ) -> anyhow::Result<bool>
    + 'a;

/// What the menu session's load made of the world (`MenuSession::world_for_scene`): ScriptManager.instance and
/// IsoWorld.metaGrid.
pub type LoadedWorld = (
    zomboid_engine::zombie::scripting::script_manager::ScriptManager,
    zomboid_engine::zombie::iso::iso_meta_grid::IsoMetaGrid,
);

/// Makes the world scene's handler on the save the port loaded, in the menu's window, over what that load made.
pub type WorldBuilder<'a> = dyn FnMut(
        &zomboid_engine::zombie::lua::world_init_host::WorldStart,
        Arc<Window>,
        Option<LoadedWorld>,
        SessionUiSlot,
    ) -> anyhow::Result<Box<dyn ApplicationHandler>>
    + 'a;

thread_local! {
    /// When the loading screen's click made `world_start` (`--start-phases`)
    static CLICK_AT: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// `--start-phases`: the time from the click that ended the loading screen to the world scene's first presented frame.
pub fn report_click_to_first_frame() {
    if let Some(t) = CLICK_AT.with(std::cell::Cell::take) {
        if std::env::args().any(|a| a == "--start-phases") {
            eprintln!(
                "[start-phase] click -> first world frame: {:.0} ms",
                t.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
}

/// The window's two phases in one event loop: the menu until its loading screen is clicked through, then the world
/// scene the builder makes, in the same window, with the menu session ticked under it.
struct Flow<'a, 'b> {
    menu: App,
    world: Option<Box<dyn ApplicationHandler>>,
    prepare: &'a mut WorldPreparer<'b>,
    build: &'a mut WorldBuilder<'b>,
    /// The session's IngameState errors already printed
    printed: usize,
    /// The session frames under the scene and their time, printed every 300
    ticks: u32,
    tick_time: std::time::Duration,
    /// The session's UI frames for the world scene
    ui: SessionUiSlot,
    /// The game folder, for the World Streamer worker started while the loading screen is up
    root: std::path::PathBuf,
    /// `prefetch_world` ran for this load
    prefetched: bool,
    /// `--start-phases`: the start of the last menu redraw and the longest time between two of them since the loading
    /// screen began (what a player sees as a frozen loading screen)
    last_redraw: Option<std::time::Instant>,
    longest_frame: std::time::Duration,
    loading_frames: u32,
}

impl ApplicationHandler for Flow<'_, '_> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        match &mut self.world {
            Some(w) => w.resumed(el),
            None => self.menu.resumed(el),
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        if let Some(w) = &mut self.world {
            if matches!(ev, WindowEvent::RedrawRequested) {
                let t = std::time::Instant::now();
                match self.menu.tick() {
                    Ok(None) => {}
                    Ok(Some(rgba)) => {
                        if let Ok(mut slot) = self.ui.lock() {
                            let serial = slot.as_ref().map_or(0, |f| f.serial + 1);
                            *slot = Some(SessionUiFrame {
                                serial,
                                width: W,
                                height: H,
                                rgba,
                            });
                        }
                    }
                    Err(e) => eprintln!("ingame: {e}"),
                }
                self.tick_time += t.elapsed();
                self.ticks += 1;
                if self.ticks % 300 == 1 {
                    println!(
                        "ingame: {} session frames, {:.2} ms each on average",
                        self.ticks,
                        self.tick_time.as_secs_f64() * 1000.0 / f64::from(self.ticks)
                    );
                }
                let errors = &self.menu.session.ingame_errors;
                if errors.len() > self.printed {
                    self.printed = errors.len();
                    eprintln!(
                        "ingame: {} distinct Lua errors or exceptions so far",
                        errors.len()
                    );
                }
            }
            w.window_event(el, id, ev);
            return;
        }
        let redraw = matches!(ev, WindowEvent::RedrawRequested);
        if redraw && self.menu.session.loading_screen_up() {
            let now = std::time::Instant::now();
            if let Some(last) = self.last_redraw {
                self.longest_frame = self.longest_frame.max(now - last);
            }
            self.last_redraw = Some(now);
            self.loading_frames += 1;
        }
        self.menu.window_event(el, id, ev);
        if !self.prefetched {
            if let Some(start) = self.menu.session.world_prefetch_start() {
                self.prefetched = true;
                let loaded = self.menu.session.world_for_scene();
                crate::prefetch_world(&self.root, &start, loaded);
            }
        }
        if self.prefetched {
            self.menu.session.world_streamer_busy = crate::prefetch_busy();
        }
        // GameLoadingState's loader thread waits at assetLock2 while the asset loading goes on: here that is the world
        // scene, one stage per loading-screen frame, so "click to start" shows only once it is made
        if redraw
            && self.menu.session.client_assets_loading
            && self.menu.session.loading.game.loader_parked
        {
            match (self.menu.session.world_prefetch_start(), &self.menu.live) {
                (Some(start), Some(live)) => {
                    let gpu = MenuGpu {
                        instance: &live.instance,
                        adapter: &live.adapter,
                        device: &live.device,
                        queue: &live.queue,
                        format: live.config.format,
                        size: (live.config.width, live.config.height),
                    };
                    let t = std::time::Instant::now();
                    let step = (self.prepare)(&start, &self.menu.session, &gpu);
                    if std::env::args().any(|a| a == "--start-phases")
                        && t.elapsed().as_millis() > 50
                    {
                        eprintln!(
                            "[start-phase] (a world stage took {:.0} ms of a loading-screen frame)",
                            t.elapsed().as_secs_f64() * 1000.0
                        );
                    }
                    match step {
                        Ok(true) => self.menu.session.client_assets_loading = false,
                        Ok(false) => {}
                        Err(e) => {
                            // the click makes it as before
                            eprintln!("world scene before the click: {e}");
                            self.menu.session.client_assets_loading = false;
                        }
                    }
                }
                // a new game: its character is only chosen, the scene is made after the click
                _ => self.menu.session.client_assets_loading = false,
            }
        }
        let Some(start) = self.menu.session.world_start.clone() else {
            return;
        };
        // the menu's surface goes; the window stays for the world scene's own
        let Some(live) = self.menu.live.take() else {
            el.exit();
            return;
        };
        let window = live.window.clone();
        drop(live);
        CLICK_AT.with(|c| c.set(Some(std::time::Instant::now())));
        crate::start_phase("click handled by the menu session (world_start set)");
        if std::env::args().any(|a| a == "--start-phases") {
            eprintln!(
                "[start-phase] loading screen: {} frames, longest {:.0} ms between two",
                self.loading_frames,
                self.longest_frame.as_secs_f64() * 1000.0
            );
        }
        println!(
            "world start: {} at {} {} {}",
            start.save_dir.display(),
            start.x,
            start.y,
            start.z
        );
        let loaded = if crate::world_prepared() {
            None
        } else {
            let loaded = self.menu.session.world_for_scene();
            crate::start_phase("world_for_scene (clone of the menu's scripts and meta grid)");
            loaded
        };
        match (self.build)(&start, window.clone(), loaded, self.ui.clone()) {
            Ok(mut w) => {
                w.resumed(el);
                self.world = Some(w);
                // the menu's last redraw asked for no next one, and a window already shown gets no first redraw from
                // the system: the scene's frames start here
                window.request_redraw();
            }
            Err(e) => {
                eprintln!("world scene: {e}");
                el.exit();
            }
        }
    }
}

/// Boots the port to the main menu, then opens the window (or writes one frame with `shot`; `logo`: the shot does
/// not skip the logos).
#[allow(clippy::too_many_arguments)]
pub fn run(
    root: &std::path::Path,
    cache_dir: &str,
    shot: Option<&str>,
    hover: Option<(i32, i32)>,
    click: Option<(i32, i32)>,
    frames: u32,
    preview: bool,
    video_frame: Option<usize>,
    logo: bool,
    loading: bool,
    prepare: &mut WorldPreparer<'_>,
    build: &mut WorldBuilder<'_>,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(cache_dir)?;
    // System.currentTimeMillis(): the host's wall clock (the menu's save name date, os.time)
    let clock_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let session =
        MenuSession::boot(root, cache_dir, clock_ms, preview).map_err(|e| anyhow::anyhow!(e))?;
    for e in &session.boot_errors {
        eprintln!("boot (not ported yet): {e}");
    }
    let mut session = session;
    session.enable_avatar_previews();
    // Dev flags for a hands-free run of the whole start (`--menu-save <Sandbox save folder name>` goes straight to the
    // loading screen of that save in the cache dir, as Continue does; `--auto-click` clicks "click to start" the
    // frame it shows): the timing of the loading screen, the click and the world scene's first frame.
    let args: Vec<String> = std::env::args().collect();
    let menu_save = args
        .iter()
        .position(|a| a == "--menu-save")
        .and_then(|i| args.get(i + 1))
        .cloned();
    if let Some(name) = &menu_save {
        let mut game = session.lm.statics.state.game.borrow_mut();
        game.game_mode = "Sandbox".into();
        game.game_save_world = name.clone();
    }
    if loading || menu_save.is_some() {
        session.start_loading();
    }
    session.main_screen_state.video_hold = video_frame;
    let mut app = App {
        session,
        cache: ImageCache::with_root(root),
        live: None,
        cursor: (0, 0),
        buttons: [false; 8],
        keys: Default::default(),
        start: std::time::Instant::now(),
        last_tick_ms: -100,
        video_serial: 0,
        last_ui: Vec::new(),
        avatar_previews: MenuAvatarSystem::new(root),
        avatar_preview_error_reported: false,
        auto_click: args.iter().any(|a| a == "--auto-click"),
    };
    if let Some(out) = shot {
        // Without `--logo`, the shot skips the TISLogoState as a player does: the left button held at (0, 0) while
        // the logos show (TISLogoState.update's Mouse.isLeftDown), released in the next state's first frame.
        if !logo {
            app.buttons[0] = true;
            for _ in 0..1000 {
                if !app.session.in_logo() {
                    break;
                }
                app.frame()?;
            }
            anyhow::ensure!(!app.session.in_logo(), "the logo state did not end");
            app.buttons[0] = false;
        }
        let mut rgba = app.frame()?;
        // the click comes first when both are given; the hover then follows the extra frames
        if let Some(c) = click.or(hover) {
            app.cursor = c;
            rgba = app.frame()?;
        }
        if click.is_some() {
            app.buttons[0] = true;
            app.frame()?;
            app.buttons[0] = false;
            app.frame()?;
            rgba = app.frame()?;
        }
        for _ in 0..frames {
            rgba = app.frame()?;
        }
        if let (Some(_), Some(h)) = (click, hover) {
            app.cursor = h;
            for _ in 0..frames.max(1) {
                rgba = app.frame()?;
            }
        }
        let file = std::io::BufWriter::new(std::fs::File::create(out)?);
        let mut enc = png::Encoder::new(file, W, H);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&rgba)?;
        return Ok(());
    }
    // the window loads the world scene under the loading screen (`--no-preload`: after the click, as before)
    app.session.client_assets_loading = !args.iter().any(|a| a == "--no-preload");
    let el = EventLoop::new()?;
    el.set_control_flow(ControlFlow::Poll);
    let mut flow = Flow {
        menu: app,
        world: None,
        prepare,
        build,
        printed: 0,
        ticks: 0,
        tick_time: Default::default(),
        ui: Default::default(),
        root: root.to_path_buf(),
        prefetched: false,
        last_redraw: None,
        longest_frame: Default::default(),
        loading_frames: 0,
    };
    el.run_app(&mut flow)?;
    Ok(())
}

/// winit's physical key as the GLFW key code a GLFW window reports for it (GLFW_KEY_*, US layout positions; -1:
/// GLFW_KEY_UNKNOWN). The game then maps it with org.lwjglx.input.KeyCodes.toLwjglKey.
fn glfw_key(c: winit::keyboard::KeyCode) -> i32 {
    use winit::keyboard::KeyCode as K;
    let letters = [
        K::KeyA,
        K::KeyB,
        K::KeyC,
        K::KeyD,
        K::KeyE,
        K::KeyF,
        K::KeyG,
        K::KeyH,
        K::KeyI,
        K::KeyJ,
        K::KeyK,
        K::KeyL,
        K::KeyM,
        K::KeyN,
        K::KeyO,
        K::KeyP,
        K::KeyQ,
        K::KeyR,
        K::KeyS,
        K::KeyT,
        K::KeyU,
        K::KeyV,
        K::KeyW,
        K::KeyX,
        K::KeyY,
        K::KeyZ,
    ];
    if let Some(i) = letters.iter().position(|&k| k == c) {
        return 65 + i as i32;
    }
    let digits = [
        K::Digit0,
        K::Digit1,
        K::Digit2,
        K::Digit3,
        K::Digit4,
        K::Digit5,
        K::Digit6,
        K::Digit7,
        K::Digit8,
        K::Digit9,
    ];
    if let Some(i) = digits.iter().position(|&k| k == c) {
        return 48 + i as i32;
    }
    let numpad = [
        K::Numpad0,
        K::Numpad1,
        K::Numpad2,
        K::Numpad3,
        K::Numpad4,
        K::Numpad5,
        K::Numpad6,
        K::Numpad7,
        K::Numpad8,
        K::Numpad9,
    ];
    if let Some(i) = numpad.iter().position(|&k| k == c) {
        return 320 + i as i32;
    }
    let f = [
        K::F1,
        K::F2,
        K::F3,
        K::F4,
        K::F5,
        K::F6,
        K::F7,
        K::F8,
        K::F9,
        K::F10,
        K::F11,
        K::F12,
        K::F13,
        K::F14,
        K::F15,
        K::F16,
        K::F17,
        K::F18,
        K::F19,
        K::F20,
        K::F21,
        K::F22,
        K::F23,
        K::F24,
        K::F25,
    ];
    if let Some(i) = f.iter().position(|&k| k == c) {
        return 290 + i as i32;
    }
    match c {
        K::Space => 32,
        K::Quote => 39,
        K::Comma => 44,
        K::Minus => 45,
        K::Period => 46,
        K::Slash => 47,
        K::Semicolon => 59,
        K::Equal => 61,
        K::BracketLeft => 91,
        K::Backslash => 92,
        K::BracketRight => 93,
        K::Backquote => 96,
        K::IntlBackslash => 162,
        K::Escape => 256,
        K::Enter => 257,
        K::Tab => 258,
        K::Backspace => 259,
        K::Insert => 260,
        K::Delete => 261,
        K::ArrowRight => 262,
        K::ArrowLeft => 263,
        K::ArrowDown => 264,
        K::ArrowUp => 265,
        K::PageUp => 266,
        K::PageDown => 267,
        K::Home => 268,
        K::End => 269,
        K::CapsLock => 280,
        K::ScrollLock => 281,
        K::NumLock => 282,
        K::PrintScreen => 283,
        K::Pause => 284,
        K::NumpadDecimal => 330,
        K::NumpadDivide => 331,
        K::NumpadMultiply => 332,
        K::NumpadSubtract => 333,
        K::NumpadAdd => 334,
        K::NumpadEnter => 335,
        K::NumpadEqual => 336,
        K::ShiftLeft => 340,
        K::ControlLeft => 341,
        K::AltLeft => 342,
        K::SuperLeft => 343,
        K::ShiftRight => 344,
        K::ControlRight => 345,
        K::AltRight => 346,
        K::SuperRight => 347,
        K::ContextMenu => 348,
        _ => -1,
    }
}
