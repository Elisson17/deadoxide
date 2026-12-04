//! `zomboid-ui`: HUD, moodles, inventory, health panel, context menu, and main menu.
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
