//! Commands sent to a live `GameSession` from keyboard/mouse input, UI actions, or `zomboid-ctl` IPC.
use serde::{Deserialize, Serialize};

/// Input and gameplay commands processed by `GameSession::apply_command`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GameCommand {
    /// Set desired movement vector in world/iso axes (`dx`, `dy` in -1.0..=1.0) and sprint/sneak flags.
    SetMove {
        dx: f32,
        dy: f32,
        #[serde(default)]
        sprint: bool,
        #[serde(default)]
        sneak: bool,
    },
    /// Aim toward a world coordinate `(x, y)`.
    Aim { x: f32, y: f32, aiming: bool },
    /// Perform a melee attack / shove in the player's facing direction.
    Attack,
    /// Toggle the nearest door/window within interaction range.
    InteractNearest,
    /// Equip an inventory item by its slot index (`None` = bare hands).
    EquipPrimary { slot: Option<usize> },
    /// Consume a food or medical item from the player's inventory by slot index.
    UseItem { slot: usize },
    /// Transfer an item between a nearby container and the player's inventory.
    TransferItem {
        from_container: String,
        to_container: String,
        item_index: usize,
    },
    /// Set simulation speed multiplier (0 = paused, 1 = normal, 2 = fast, 3 = ultra).
    SetSpeed { speed: u8 },
    /// Advance the simulation by `ticks` fixed 60 Hz steps (used by headless tests and `zomboid-ctl`).
    StepTicks { ticks: u32 },
    /// Spawn a zombie at `(x, y)` for testing / scenario setup.
    SpawnZombie { x: f32, y: f32, sprinter: bool },
    /// Persist the current live session snapshot to a JSON file on disk.
    SaveGame { path: String },
}
