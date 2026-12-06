//! Bridge between the native desktop client (`DesktopPlayer`, save files) and the 1:1
//! `zomboid-ui` HUD renderer (`ClockAssets`, `Moodles/64`, `Sidebar/48`, BMFont) + `zomboid-audio`.
use crate::desktop_player::DesktopPlayer;
use std::path::Path;
use zomboid_audio::AudioEngine;
use zomboid_game::GameSession;
use zomboid_ui::{UiRenderer, UiState};

#[derive(Clone, Copy, Debug, Default)]
pub struct HudOptions {
    pub enabled: bool,
    pub show_inventory: bool,
    pub show_health: bool,
}

/// Draw the original-asset 1:1 HUD (`ClockAssets`, `Moodles/64`, `Sidebar/48`, BMFont, HP/END)
/// on top of an already-rendered world frame (`LoadOp::Load`), indexing FMOD banks alongside.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_overlay(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    view: &wgpu::TextureView,
    format: wgpu::TextureFormat,
    size: (u32, u32),
    root: &Path,
    save_dir: Option<&Path>,
    opts: HudOptions,
    real_player: Option<&DesktopPlayer>,
) -> anyhow::Result<()> {
    let mut session = save_dir
        .and_then(|d| GameSession::from_save(d, root).ok())
        .unwrap_or_else(|| GameSession::new(0.0, 0.0, 0));
    if let Some(dp) = real_player {
        let p = &dp.controller.player;
        session.player_x = p.base.moving.x;
        session.player_y = p.base.moving.y;
        session.player_z = p.base.moving.z.floor() as i32;
    }
    let snap = session.snapshot();

    let mut audio = AudioEngine::default();
    if let Ok(n) = audio.load_banks(root) {
        println!("audio: indexed {n} FMOD events");
    }

    let mut ui = UiRenderer::new(device, format);
    if let Ok(n) = ui.load_game_assets(device, queue, root) {
        println!("ui: loaded {n} original PZ UI/BMFont assets");
    }
    let state = UiState {
        show_inventory: opts.show_inventory,
        show_health: opts.show_health,
        show_main_menu: false,
    };

    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("zomboid_ui_hud_overlay"),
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
        ui.draw(device, queue, &mut pass, size, &snap, &state);
    }
    queue.submit([enc.finish()]);
    Ok(())
}
