//! Initial title-screen slice. Original game assets stay in the player's install.
mod assets;
mod model;
use super::{Camera, Gfx, Live};
use anyhow::{Context, Result};
use assets::Assets;
use model::{Action, Layout, Model};
use std::{
    path::PathBuf,
    process::{Child, Command},
    sync::Arc,
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Fullscreen, Window, WindowId},
};

fn camera(w: u32, h: u32) -> Camera {
    Camera {
        center: [960.0, 540.0],
        zoom: Layout::new(w, h).scale,
        max_level: 0,
        ambient: 1.0,
    }
}
/// Explicit menu flags preserve all existing world/headless commands.
pub fn requested(args: &[String]) -> bool {
    args.len() == 1 || args.iter().any(|s| s == "--menu" || s == "--menu-shot")
}
pub fn run(args: &[String]) -> Result<()> {
    let root = args
        .get(1)
        .filter(|s| !s.starts_with('-'))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("PZ_ROOT").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(".."));
    let mut assets = Assets::load(&root)?;
    let model = Model::default();
    let portuguese = std::env::var("ZOMBOID_LANG").is_ok_and(|v| v.eq_ignore_ascii_case("PTBR"));
    assets.compose(&model, portuguese, "");
    if let Some(i) = args.iter().position(|s| s == "--menu-shot") {
        let out = args
            .get(i + 1)
            .filter(|s| !s.starts_with('-'))
            .context("--menu-shot requires an output PNG path")?;
        let size = if let Some(j) = args.iter().position(|s| s == "--menu-size") {
            let w: u32 = args
                .get(j + 1)
                .context("--menu-size requires width height")?
                .parse()?;
            let h: u32 = args
                .get(j + 2)
                .context("--menu-size requires width height")?
                .parse()?;
            anyhow::ensure!(
                (320..=3840).contains(&w) && (240..=2160).contains(&h),
                "Menu screenshot dimensions out of range"
            );
            (w, h)
        } else {
            (1280, 720)
        };
        return super::screenshot(
            &assets.scene,
            camera(size.0, size.1),
            size,
            None,
            vec![],
            out,
        );
    }
    let event_loop = EventLoop::new()?;
    let mut app = MenuApp {
        assets,
        model,
        root,
        portuguese,
        live: None,
        cursor: None,
        shift: false,
        status: String::new(),
        error: None,
        child: None,
        minimized: false,
    };
    event_loop.set_control_flow(ControlFlow::Wait);
    event_loop.run_app(&mut app)?;
    if let Some(error) = app.error {
        return Err(error);
    }
    Ok(())
}
struct MenuApp {
    assets: Assets,
    model: Model,
    root: PathBuf,
    portuguese: bool,
    live: Option<Live>,
    cursor: Option<(f64, f64)>,
    shift: bool,
    status: String,
    error: Option<anyhow::Error>,
    child: Option<Child>,
    minimized: bool,
}
impl MenuApp {
    fn initialize(&mut self, el: &ActiveEventLoop) -> Result<()> {
        let window = Arc::new(
            el.create_window(
                Window::default_attributes()
                    .with_title("Project Zomboid — Rust Edition | DeadOxide")
                    .with_inner_size(LogicalSize::new(1280, 720))
                    .with_min_inner_size(LogicalSize::new(640, 360)),
            )?,
        );
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone())?;
        let (adapter, device, queue) = super::init_device(&instance, Some(&surface))?;
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .context("No compatible surface format")?;
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: *caps.alpha_modes.first().context("No surface alpha mode")?,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: Default::default(),
        };
        surface.configure(&device, &config);
        let gfx = Gfx::new(device, queue, format, &self.assets.scene);
        window.request_redraw();
        self.live = Some(Live {
            window,
            surface,
            config,
            gfx,
        });
        Ok(())
    }
    fn hit(&self) -> Option<usize> {
        let live = self.live.as_ref()?;
        let (x, y) = self.cursor?;
        let (x, y) = Layout::new(live.config.width, live.config.height).point(x, y)?;
        self.model.hit(x, y)
    }
    fn refresh(&mut self) {
        self.assets
            .compose(&self.model, self.portuguese, &self.status);
        if let Some(l) = &mut self.live {
            l.gfx.set_instances(&self.assets.scene);
            l.window.request_redraw();
        }
    }
    fn action(&mut self, action: Option<Action>, el: &ActiveEventLoop) {
        match action {
            Some(Action::Exit) => {
                if self.child.is_none() {
                    el.exit();
                } else {
                    self.status = if self.portuguese {
                        "Feche a janela do mapa antes de sair."
                    } else {
                        "Close the map window before quitting."
                    }
                    .into();
                }
            }
            Some(Action::Language) => self.portuguese = !self.portuguese,
            Some(Action::Fullscreen) => {
                if let Some(l) = &self.live {
                    l.window.set_fullscreen(if l.window.fullscreen().is_some() {
                        None
                    } else {
                        Some(Fullscreen::Borderless(None))
                    });
                }
            }
            Some(Action::Explore) if self.child.is_none() => {
                let result = std::env::current_exe()
                    .and_then(|exe| Command::new(exe).arg(&self.root).arg("32_45").spawn());
                match result {
                    Ok(child) => {
                        self.child = Some(child);
                        self.status = if self.portuguese {
                            "Abrindo mapa experimental em outra janela..."
                        } else {
                            "Opening experimental map in another window..."
                        }
                        .into();
                    }
                    Err(e) => self.status = format!("Cannot open map: {e}"),
                }
            }
            Some(Action::Explore) | None => {}
        }
        self.refresh();
    }
}
impl ApplicationHandler for MenuApp {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.live.is_none() {
            if let Err(e) = self.initialize(el) {
                self.error = Some(e);
                el.exit();
            }
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.model.page = model::Page::Quit;
                self.model.selected = Some(0);
                self.refresh();
            }
            WindowEvent::Resized(size) => {
                self.minimized = size.width == 0 || size.height == 0;
                self.cursor = None;
                if !self.minimized {
                    if let Some(l) = &mut self.live {
                        l.config.width = size.width;
                        l.config.height = size.height;
                        l.surface.configure(&l.gfx.device, &l.config);
                        l.window.request_redraw();
                    }
                }
            }
            WindowEvent::ModifiersChanged(m) => self.shift = m.state().shift_key(),
            WindowEvent::CursorLeft { .. } => {
                self.cursor = None;
                self.model.selected = None;
                self.refresh();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some((position.x, position.y));
                let hit = self.hit();
                if self.model.selected != hit {
                    self.model.selected = hit;
                    self.refresh();
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } => {
                self.model.selected = self.hit();
                let action = self.model.activate();
                self.action(action, el);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::ArrowDown) => self.model.navigate(1),
                    PhysicalKey::Code(KeyCode::ArrowUp) => self.model.navigate(-1),
                    PhysicalKey::Code(KeyCode::Tab) => {
                        self.model.navigate(if self.shift { -1 } else { 1 })
                    }
                    PhysicalKey::Code(KeyCode::Escape) if !event.repeat => self.model.back(),
                    PhysicalKey::Code(KeyCode::Enter | KeyCode::Space) if !event.repeat => {
                        let action = self.model.activate();
                        self.action(action, el);
                    }
                    PhysicalKey::Code(KeyCode::F11) if !event.repeat => {
                        self.action(Some(Action::Fullscreen), el)
                    }
                    _ => {}
                }
                self.refresh();
            }
            WindowEvent::RedrawRequested if !self.minimized => {
                if let Some(l) = &self.live {
                    use wgpu::CurrentSurfaceTexture as T;
                    match l.surface.get_current_texture() {
                        T::Success(f) | T::Suboptimal(f) => {
                            let view = f.texture.create_view(&Default::default());
                            l.gfx.draw(
                                &view,
                                (l.config.width, l.config.height),
                                camera(l.config.width, l.config.height),
                                &[],
                            );
                            l.gfx.queue.present(f);
                        }
                        T::Outdated | T::Lost => {
                            l.surface.configure(&l.gfx.device, &l.config);
                            l.window.request_redraw();
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(child) = &mut self.child {
            match child.try_wait() {
                Ok(Some(code)) => {
                    self.child = None;
                    self.status = if code.success() {
                        String::new()
                    } else {
                        format!("Map exited: {code}")
                    };
                    self.refresh();
                }
                Err(e) => {
                    self.status = format!("Map process: {e}");
                    self.refresh();
                }
                Ok(None) => {}
            }
        }
        el.set_control_flow(if self.child.is_some() {
            ControlFlow::WaitUntil(
                std::time::Instant::now() + std::time::Duration::from_millis(250),
            )
        } else {
            ControlFlow::Wait
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn explicit_world_and_headless_modes_are_preserved() {
        assert!(!requested(&args(&["client", "/game", "32_45"])));
        assert!(!requested(&args(&[
            "client",
            "/game",
            "--shot",
            "world.png"
        ])));
        assert!(!requested(&args(&[
            "client",
            "/game",
            "--headless-ticks",
            "10"
        ])));
        assert!(requested(&args(&["client"])));
        assert!(requested(&args(&["client", "/game", "--menu"])));
    }
    #[test]
    fn missing_install_returns_a_useful_error() {
        let error =
            match Assets::load(PathBuf::from("/nonexistent-deadoxide-test-install").as_path()) {
                Ok(_) => panic!("unexpected installation"),
                Err(e) => e,
            };
        assert!(error.to_string().contains("PZ_ROOT"));
    }
}
