//! Read-only serializable snapshot of a live `GameSession`.
//!
//! Shared contract between `zomboid-game` (simulation), `zomboid-render` (2D/3D rendering),
//! `zomboid-ui` (HUD/inventory/health/menus), `zomboid-audio` (FMOD sound triggers), and
//! `zomboid-ctl` (live JSON IPC, analogous to `horizon-ctl`).
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameSnapshot {
    pub tick: u64,
    pub speed: u8,
    pub paused: bool,
    pub time: TimeSnapshot,
    pub climate: ClimateSnapshot,
    pub player: PlayerSnapshot,
    pub zombies: Vec<ZombieSnapshot>,
    pub containers: Vec<ContainerSnapshot>,
    pub sound_events: Vec<SoundEventSnapshot>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimeSnapshot {
    pub day: i32,
    pub month: i32,
    pub year: i32,
    pub time_of_day: f32,
    pub world_age_hours: f64,
    pub nights_survived: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClimateSnapshot {
    pub ambient_light: f32,
    pub temperature_c: f32,
    pub rain_intensity: f32,
    pub fog_intensity: f32,
    pub wind_intensity: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerSnapshot {
    pub x: f32,
    pub y: f32,
    pub z: i32,
    pub facing_x: f32,
    pub facing_y: f32,
    pub moving: bool,
    pub sprinting: bool,
    pub sneaking: bool,
    pub aiming: bool,
    pub attacking: bool,
    pub attack_cooldown: u16,
    pub dead: bool,
    pub health: f32,
    pub endurance: f32,
    pub fatigue: f32,
    pub hunger: f32,
    pub thirst: f32,
    pub panic: f32,
    pub stress: f32,
    pub body_temp_c: f32,
    pub equipped_primary: Option<String>,
    pub moodles: Vec<MoodleSnapshot>,
    pub inventory: ContainerSnapshot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoodleSnapshot {
    pub id: String,
    pub level: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemSnapshot {
    pub id: i32,
    pub full_type: String,
    pub name: String,
    pub category: String,
    pub weight: f32,
    pub condition: i32,
    pub condition_max: i32,
    pub count: i32,
    pub equipped: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContainerSnapshot {
    pub id: String,
    pub label: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub capacity: f32,
    pub weight: f32,
    pub items: Vec<ItemSnapshot>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZombieSnapshot {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub z: i32,
    pub facing_x: f32,
    pub facing_y: f32,
    pub health: f32,
    pub max_health: f32,
    pub state: ZombieStateKind,
    pub sprinter: bool,
    pub hit_flash: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZombieStateKind {
    Idle,
    Lunge,
    Attack,
    StaggerBack,
    OnGround,
    Dead,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoundEventSnapshot {
    pub event: String,
    pub x: f32,
    pub y: f32,
    pub z: i32,
    pub volume: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyPartSnapshot {
    pub index: i32,
    pub name: String,
    pub health: f32,
    pub bleeding: bool,
    pub bandaged: bool,
    pub scratched: bool,
    pub bitten: bool,
    pub deep_wounded: bool,
    pub pain: f32,
}
