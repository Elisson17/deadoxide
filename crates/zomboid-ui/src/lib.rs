//! `zomboid-ui`: 1:1 Project Zomboid HUD, moodles, inventory, health panel, context menu, and
//! `wgpu` 2D overlay renderer.
pub mod font;
pub mod hud;
pub mod renderer;

pub use hud::{build_hud, HudDrawList, UiQuad};
pub use renderer::UiRenderer;

use zomboid_game::{GameCommand, GameSnapshot};

/// UI visibility state owned by the client shell.
#[derive(Clone, Debug, Default)]
pub struct UiState {
    pub show_inventory: bool,
    pub show_health: bool,
    pub show_main_menu: bool,
}

/// Format a concise status line for window title / headless overlay diagnostics.
pub fn status_summary(snap: &GameSnapshot) -> String {
    let h = snap.time.time_of_day.floor() as i32;
    let m = ((snap.time.time_of_day - h as f32) * 60.0).floor() as i32;
    let alive_z = snap
        .zombies
        .iter()
        .filter(|z| z.state != zomboid_game::ZombieStateKind::Dead)
        .count();
    format!(
        "HP {:.0} | {:02}:{:02} | Zombies {} | Items {}",
        snap.player.health,
        h,
        m,
        alive_z,
        snap.player.inventory.items.len()
    )
}

/// Placeholder hook for UI-emitted gameplay commands (inventory click, eat, bandage, menu actions).
pub fn drain_commands(_state: &mut UiState) -> Vec<GameCommand> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use zomboid_game::{
        ClimateSnapshot, ContainerSnapshot, ItemSnapshot, MoodleSnapshot, PlayerSnapshot,
        TimeSnapshot,
    };

    fn sample_snapshot() -> GameSnapshot {
        GameSnapshot {
            tick: 120,
            speed: 2,
            paused: false,
            time: TimeSnapshot {
                day: 9,
                month: 7,
                year: 1993,
                time_of_day: 9.5, // 09:30
                world_age_hours: 2.5,
                nights_survived: 0,
            },
            climate: ClimateSnapshot {
                ambient_light: 1.0,
                temperature_c: 22.4,
                rain_intensity: 0.0,
                fog_intensity: 0.0,
                wind_intensity: 0.1,
            },
            player: PlayerSnapshot {
                x: 10.0,
                y: 10.0,
                z: 0,
                facing_x: 0.0,
                facing_y: 1.0,
                moving: false,
                sprinting: false,
                sneaking: false,
                aiming: false,
                attacking: false,
                attack_cooldown: 0,
                dead: false,
                health: 86.0,
                endurance: 0.72,
                fatigue: 0.15,
                hunger: 0.45,
                thirst: 0.65,
                panic: 0.30,
                stress: 0.10,
                body_temp_c: 37.0,
                equipped_primary: Some("Baseball Bat".into()),
                moodles: vec![
                    MoodleSnapshot {
                        id: "Hungry".into(),
                        level: 2,
                    },
                    MoodleSnapshot {
                        id: "Thirst".into(),
                        level: 3,
                    },
                    MoodleSnapshot {
                        id: "Endurance".into(),
                        level: 1,
                    },
                    MoodleSnapshot {
                        id: "Panic".into(),
                        level: 4,
                    },
                ],
                inventory: ContainerSnapshot {
                    id: "player".into(),
                    label: "Inventory".into(),
                    x: 10,
                    y: 10,
                    z: 0,
                    capacity: 15.0,
                    weight: 3.4,
                    items: vec![
                        ItemSnapshot {
                            id: 1,
                            full_type: "Base.BaseballBat".into(),
                            name: "Baseball Bat".into(),
                            category: "Weapon".into(),
                            weight: 2.0,
                            condition: 12,
                            condition_max: 15,
                            count: 1,
                            equipped: true,
                        },
                        ItemSnapshot {
                            id: 2,
                            full_type: "Base.Bandage".into(),
                            name: "Bandage".into(),
                            category: "Medical".into(),
                            weight: 0.2,
                            condition: 1,
                            condition_max: 1,
                            count: 3,
                            equipped: false,
                        },
                    ],
                },
            },
            zombies: Vec::new(),
            containers: Vec::new(),
            sound_events: Vec::new(),
        }
    }

    #[test]
    fn font_atlas_has_expected_dimensions_and_pixels() {
        let rgba = font::build_atlas_rgba();
        assert_eq!(rgba.len(), (font::ATLAS_W * font::ATLAS_H * 4) as usize);
        // Space (index 0) is blank; 'A' and '°' have lit pixels.
        let lit_pixels = rgba.chunks_exact(4).filter(|px| px[3] == 255).count();
        assert!(lit_pixels > 500, "expected glyph pixels in atlas");
        let uv_deg = font::glyph_uv('°');
        assert!(uv_deg[2] > uv_deg[0] && uv_deg[3] > uv_deg[1]);
    }

    #[test]
    fn hud_renders_watch_moodles_hotbar_and_left_rail() {
        let snap = sample_snapshot();
        let state = UiState::default();
        let dl = build_hud((1280, 720), &snap, &state);

        assert!(dl.rect_quad_count() > 20);
        assert!(dl.glyph_quad_count() > 50);

        // Watch widget text: time, date, temp, speed
        assert!(dl.texts.iter().any(|t| t == "09:30"));
        assert!(dl.texts.iter().any(|t| t == "09/07"));
        assert!(dl.texts.iter().any(|t| t == "22.4°C"));
        assert!(dl.texts.iter().any(|t| t == ">>"));

        // Moodle badges & tags
        assert!(dl.texts.iter().any(|t| t == "HNG"));
        assert!(dl.texts.iter().any(|t| t == "THR"));
        assert!(dl.texts.iter().any(|t| t == "END"));
        assert!(dl.texts.iter().any(|t| t == "PNC"));
        assert!(dl.texts.iter().any(|t| t == "Hungry L2"));
        assert!(dl.texts.iter().any(|t| t == "Panic L4"));

        // Bottom hotbar: equipped primary + HP & END
        assert!(dl.texts.iter().any(|t| t == "Baseball Bat"));
        assert!(dl.texts.iter().any(|t| t.contains("HP")));
        assert!(dl.texts.iter().any(|t| t.contains("END")));

        // Panels hidden by default
        assert!(!dl.texts.iter().any(|t| t == "INVENTORY"));
        assert!(!dl.texts.iter().any(|t| t == "HEALTH"));
    }

    #[test]
    fn collapsible_inventory_and_health_panels_emit_items_and_vitals() {
        let snap = sample_snapshot();
        let state = UiState {
            show_inventory: true,
            show_health: true,
            show_main_menu: false,
        };
        let dl_closed = build_hud((1280, 720), &snap, &UiState::default());
        let dl_open = build_hud((1280, 720), &snap, &state);

        assert!(dl_open.quads.len() > dl_closed.quads.len());
        assert!(dl_open.texts.iter().any(|t| t == "INVENTORY"));
        assert!(dl_open.texts.iter().any(|t| t == "3.4/15.0"));
        assert!(dl_open.texts.iter().any(|t| t.contains("[E] Baseball Bat")));
        assert!(dl_open.texts.iter().any(|t| t.contains("Bandage x3")));

        assert!(dl_open.texts.iter().any(|t| t == "HEALTH"));
        assert!(dl_open.texts.iter().any(|t| t == "Healthy"));
        assert!(dl_open.texts.iter().any(|t| t == "HP: 86/100"));
        assert!(dl_open.texts.iter().any(|t| t == "Body Temp: 37.0°C"));
    }

    #[test]
    fn paused_speed_and_dead_banner_render_properly() {
        let mut snap = sample_snapshot();
        snap.paused = true;
        snap.player.dead = true;
        snap.player.health = 0.0;
        snap.player.equipped_primary = None;
        snap.player.inventory.items.clear();

        let state = UiState {
            show_inventory: true,
            show_health: true,
            show_main_menu: false,
        };
        let dl = build_hud((1280, 720), &snap, &state);

        assert!(dl.texts.iter().any(|t| t == "||"));
        assert!(dl.texts.iter().any(|t| t == "Unarmed"));
        assert!(dl.texts.iter().any(|t| t == "(Empty)"));
        assert!(dl.texts.iter().any(|t| t == "Deceased"));
        assert!(dl.texts.iter().any(|t| t == "YOU DIED"));
    }

    #[test]
    fn status_summary_and_drain_commands_stay_compatible() {
        let snap = sample_snapshot();
        let summary = status_summary(&snap);
        assert!(summary.contains("HP 86"));
        assert!(summary.contains("09:30"));
        assert!(summary.contains("Items 2"));

        let mut state = UiState::default();
        assert!(drain_commands(&mut state).is_empty());
    }
}
