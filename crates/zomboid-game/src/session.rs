//! Live 60 Hz `GameSession` tying `zomboid-engine` (`GameTime`, `BodyDamage`) and `zomboid-scene`
//! (`Collision`, dynamic doors) together with live zombies, melee combat, player inventory, and
//! nearby loot containers.
use crate::commands::GameCommand;
use crate::snapshot::{
    ClimateSnapshot, ContainerSnapshot, GameSnapshot, ItemSnapshot, MoodleSnapshot, PlayerSnapshot,
    SoundEventSnapshot, TimeSnapshot, ZombieSnapshot, ZombieStateKind,
};
use zomboid_engine::zombie::characters::body_damage::body_damage::BodyDamage;
use zomboid_engine::zombie::game_time::GameTime;
use zomboid_scene::sim::Collision;

pub const TICK_HZ: f32 = 60.0;
const WALK_SPEED: f32 = 2.6;
const SPRINT_SPEED: f32 = 4.6;
const SNEAK_SPEED: f32 = 1.6;
const ZOMBIE_WALK_SPEED: f32 = 1.35;
const ZOMBIE_SPRINTER_SPEED: f32 = 3.6;

#[derive(Clone, Debug)]
struct LiveZombie {
    id: u32,
    x: f32,
    y: f32,
    z: i32,
    facing_x: f32,
    facing_y: f32,
    health: f32,
    max_health: f32,
    state: ZombieStateKind,
    state_ticks: u16,
    sprinter: bool,
    hit_flash: u8,
    attack_cooldown: u16,
}

#[derive(Clone, Debug)]
pub struct GameSession {
    pub tick: u64,
    pub speed: u8,
    pub game_time: GameTime,
    pub body_damage: BodyDamage,
    pub player_x: f32,
    pub player_y: f32,
    pub player_z: i32,
    pub facing_x: f32,
    pub facing_y: f32,
    move_dx: f32,
    move_dy: f32,
    sprinting: bool,
    sneaking: bool,
    aiming: bool,
    attack_cooldown: u16,
    attacking_ticks: u8,
    endurance: f32,
    fatigue: f32,
    hunger: f32,
    thirst: f32,
    panic: f32,
    stress: f32,
    body_temp_c: f32,
    equipped_primary: Option<usize>,
    inventory: Vec<ItemSnapshot>,
    containers: Vec<ContainerSnapshot>,
    zombies: Vec<LiveZombie>,
    next_zombie_id: u32,
    next_item_id: i32,
    pending_sounds: Vec<SoundEventSnapshot>,
    /// Set to `true` when `InteractNearest` is requested; the host scene toggles the nearest door.
    pub interact_requested: bool,
}

impl GameSession {
    /// Start a live session at `(x, y, z)` with starter gear and a default nearby loot container.
    pub fn new(x: f32, y: f32, z: i32) -> Self {
        let game_time = GameTime {
            time_of_day: 9.0,
            ..Default::default()
        };
        let body_damage = BodyDamage::new(true);
        let mut session = Self {
            tick: 0,
            speed: 1,
            game_time,
            body_damage,
            player_x: x,
            player_y: y,
            player_z: z,
            facing_x: 0.0,
            facing_y: 1.0,
            move_dx: 0.0,
            move_dy: 0.0,
            sprinting: false,
            sneaking: false,
            aiming: false,
            attack_cooldown: 0,
            attacking_ticks: 0,
            endurance: 1.0,
            fatigue: 0.0,
            hunger: 0.05,
            thirst: 0.05,
            panic: 0.0,
            stress: 0.0,
            body_temp_c: 37.0,
            equipped_primary: Some(0),
            inventory: Vec::new(),
            containers: Vec::new(),
            zombies: Vec::new(),
            next_zombie_id: 1,
            next_item_id: 1000,
            pending_sounds: Vec::new(),
            interact_requested: false,
        };
        session.add_player_item("Base.BaseballBat", "Baseball Bat", "Weapon", 2.0, 15, true);
        session.add_player_item("Base.Bandage", "Bandage", "FirstAid", 0.1, 1, false);
        session.add_player_item("Base.Apple", "Apple", "Food", 0.2, 1, false);
        session.add_player_item(
            "Base.WaterBottleFull",
            "Water Bottle",
            "Food",
            0.8,
            1,
            false,
        );
        session
    }

    pub fn add_player_item(
        &mut self,
        full_type: &str,
        name: &str,
        category: &str,
        weight: f32,
        condition_max: i32,
        equipped: bool,
    ) {
        let id = self.next_item_id;
        self.next_item_id += 1;
        self.inventory.push(ItemSnapshot {
            id,
            full_type: full_type.to_string(),
            name: name.to_string(),
            category: category.to_string(),
            weight,
            condition: condition_max,
            condition_max,
            count: 1,
            equipped,
        });
    }

    pub fn add_container(&mut self, container: ContainerSnapshot) {
        self.containers.push(container);
    }

    /// Spawn a live zombie at `(x, y)` on the player's level.
    pub fn spawn_zombie(&mut self, x: f32, y: f32, sprinter: bool) -> u32 {
        let id = self.next_zombie_id;
        self.next_zombie_id += 1;
        self.zombies.push(LiveZombie {
            id,
            x,
            y,
            z: self.player_z,
            facing_x: 0.0,
            facing_y: 1.0,
            health: 1.5,
            max_health: 1.5,
            state: ZombieStateKind::Idle,
            state_ticks: 0,
            sprinter,
            hit_flash: 0,
            attack_cooldown: 0,
        });
        id
    }

    /// Seed a small neighborhood of zombies around the spawn point on walkable squares.
    pub fn seed_zombies_around(&mut self, col: &Collision) {
        let offsets = [
            (4.5, 2.5, false),
            (-5.0, 3.5, false),
            (6.5, -4.5, false),
            (-3.5, -6.0, true),
        ];
        for (ox, oy, sprinter) in offsets {
            let zx = self.player_x + ox;
            let zy = self.player_y + oy;
            if !col.blocked(zx.floor() as i32, zy.floor() as i32, self.player_z) {
                self.spawn_zombie(zx, zy, sprinter);
            }
        }
    }

    /// Apply an input or IPC `GameCommand`.
    pub fn apply_command(&mut self, cmd: GameCommand, col: &Collision) {
        match cmd {
            GameCommand::SetMove {
                dx,
                dy,
                sprint,
                sneak,
            } => {
                self.move_dx = dx.clamp(-1.0, 1.0);
                self.move_dy = dy.clamp(-1.0, 1.0);
                self.sprinting = sprint;
                self.sneaking = sneak;
                let len = (self.move_dx * self.move_dx + self.move_dy * self.move_dy).sqrt();
                if len > 0.01 && !self.aiming {
                    self.facing_x = self.move_dx / len;
                    self.facing_y = self.move_dy / len;
                }
            }
            GameCommand::Aim { x, y, aiming } => {
                self.aiming = aiming;
                let dx = x - self.player_x;
                let dy = y - self.player_y;
                let len = (dx * dx + dy * dy).sqrt();
                if len > 0.001 {
                    self.facing_x = dx / len;
                    self.facing_y = dy / len;
                }
            }
            GameCommand::Attack => self.perform_attack(),
            GameCommand::InteractNearest => {
                self.interact_requested = true;
                self.emit_sound("event:/World/DoorToggle", self.player_x, self.player_y, 0.8);
            }
            GameCommand::EquipPrimary { slot } => {
                for item in &mut self.inventory {
                    item.equipped = false;
                }
                if let Some(idx) = slot {
                    if let Some(item) = self.inventory.get_mut(idx) {
                        item.equipped = true;
                        self.equipped_primary = Some(idx);
                    }
                } else {
                    self.equipped_primary = None;
                }
            }
            GameCommand::UseItem { slot } => {
                if let Some(item) = self.inventory.get(slot).cloned() {
                    match item.category.as_str() {
                        "Food" => {
                            if item.full_type.contains("Water") {
                                self.thirst = (self.thirst - 0.35).max(0.0);
                            } else {
                                self.hunger = (self.hunger - 0.25).max(0.0);
                            }
                            self.inventory.remove(slot);
                            self.fix_equipped_after_remove(slot);
                            self.emit_sound(
                                "event:/Character/Eat",
                                self.player_x,
                                self.player_y,
                                0.6,
                            );
                        }
                        "FirstAid" => {
                            let heal = 25.0f32;
                            self.body_damage.overall_body_health =
                                (self.body_damage.overall_body_health + heal).min(100.0);
                            self.inventory.remove(slot);
                            self.fix_equipped_after_remove(slot);
                            self.emit_sound(
                                "event:/Character/Bandage",
                                self.player_x,
                                self.player_y,
                                0.6,
                            );
                        }
                        _ => {}
                    }
                }
            }
            GameCommand::TransferItem {
                from_container,
                to_container,
                item_index,
            } => {
                if from_container == "player" {
                    if item_index < self.inventory.len() {
                        if let Some(dst) = self.containers.iter_mut().find(|c| c.id == to_container)
                        {
                            let mut item = self.inventory.remove(item_index);
                            item.equipped = false;
                            dst.weight += item.weight;
                            dst.items.push(item);
                            self.fix_equipped_after_remove(item_index);
                        }
                    }
                } else if to_container == "player" {
                    if let Some(src) = self.containers.iter_mut().find(|c| c.id == from_container) {
                        if item_index < src.items.len() {
                            let item = src.items.remove(item_index);
                            src.weight = (src.weight - item.weight).max(0.0);
                            self.inventory.push(item);
                        }
                    }
                }
            }
            GameCommand::SetSpeed { speed } => {
                self.speed = speed.min(3);
            }
            GameCommand::StepTicks { ticks } => {
                for _ in 0..ticks {
                    self.step_one(col);
                }
            }
            GameCommand::SpawnZombie { x, y, sprinter } => {
                self.spawn_zombie(x, y, sprinter);
            }
        }
    }

    fn fix_equipped_after_remove(&mut self, removed: usize) {
        self.equipped_primary = match self.equipped_primary {
            Some(eq) if eq == removed => None,
            Some(eq) if eq > removed => Some(eq - 1),
            other => other,
        };
    }

    fn emit_sound(&mut self, event: &str, x: f32, y: f32, volume: f32) {
        self.pending_sounds.push(SoundEventSnapshot {
            event: event.to_string(),
            x,
            y,
            z: self.player_z,
            volume,
        });
    }

    fn perform_attack(&mut self) {
        if self.attack_cooldown > 0 || self.body_damage.overall_body_health <= 0.0 {
            return;
        }
        let has_weapon = self.equipped_primary.is_some();
        let range = if has_weapon { 1.65 } else { 1.15 };
        let damage = if has_weapon { 0.85 } else { 0.35 };
        self.attack_cooldown = if has_weapon { 28 } else { 22 };
        self.attacking_ticks = 12;
        self.endurance = (self.endurance - 0.04).max(0.0);
        self.emit_sound(
            if has_weapon {
                "event:/Weapon/BaseballBatSwing"
            } else {
                "event:/Character/Shove"
            },
            self.player_x,
            self.player_y,
            0.9,
        );

        let mut hit_any = false;
        let mut hit_pos = None;
        for z in &mut self.zombies {
            if z.state == ZombieStateKind::Dead || z.z != self.player_z {
                continue;
            }
            let dx = z.x - self.player_x;
            let dy = z.y - self.player_y;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > range || dist < 0.001 {
                continue;
            }
            let dot = (dx * self.facing_x + dy * self.facing_y) / dist;
            if dot < 0.25 {
                continue;
            }
            z.health -= damage;
            z.hit_flash = 10;
            hit_any = true;
            hit_pos = Some((z.x, z.y));
            if z.health <= 0.0 {
                z.health = 0.0;
                z.state = ZombieStateKind::Dead;
                z.state_ticks = 0;
            } else {
                z.state = ZombieStateKind::StaggerBack;
                z.state_ticks = 30;
                z.x += (dx / dist) * 0.35;
                z.y += (dy / dist) * 0.35;
            }
        }
        if hit_any {
            if let Some((hx, hy)) = hit_pos {
                self.emit_sound("event:/Weapon/BaseballBatHit", hx, hy, 1.0);
            }
        }
    }

    /// Advance by `speed` ticks (no-op if paused).
    pub fn step(&mut self, col: &Collision) {
        let steps = match self.speed {
            0 => 0,
            1 => 1,
            2 => 3,
            _ => 8,
        };
        for _ in 0..steps {
            self.step_one(col);
        }
    }

    /// Advance one fixed 60 Hz simulation tick.
    pub fn step_one(&mut self, col: &Collision) {
        self.tick += 1;
        // Game clock: 1 in-game hour = 150s at 1x (default 1-hour day length = 2.5 min/hour)
        let dt_hours = (1.0 / TICK_HZ) / 150.0;
        self.game_time.time_of_day += dt_hours;
        if self.game_time.time_of_day >= 24.0 {
            self.game_time.time_of_day -= 24.0;
            self.game_time.day += 1;
            self.game_time.nights_survived += 1;
        }

        if self.attack_cooldown > 0 {
            self.attack_cooldown -= 1;
        }
        if self.attacking_ticks > 0 {
            self.attacking_ticks -= 1;
        }

        // Player movement with collision sliding
        let dt = 1.0 / TICK_HZ;
        let len = (self.move_dx * self.move_dx + self.move_dy * self.move_dy).sqrt();
        let alive = self.body_damage.overall_body_health > 0.0;
        if alive && len > 0.01 {
            let speed = if self.sprinting && self.endurance > 0.05 {
                self.endurance = (self.endurance - 0.0008).max(0.0);
                SPRINT_SPEED
            } else if self.sneaking {
                SNEAK_SPEED
            } else {
                WALK_SPEED
            };
            let nx = self.player_x + (self.move_dx / len) * speed * dt;
            let ny = self.player_y + (self.move_dy / len) * speed * dt;
            let cur_sq = (self.player_x.floor() as i32, self.player_y.floor() as i32);
            let try_x = (nx.floor() as i32, cur_sq.1);
            if try_x == cur_sq || col.can_step(cur_sq, try_x, self.player_z) {
                self.player_x = nx;
            }
            let cur_sq = (self.player_x.floor() as i32, self.player_y.floor() as i32);
            let try_y = (cur_sq.0, ny.floor() as i32);
            if try_y == cur_sq || col.can_step(cur_sq, try_y, self.player_z) {
                self.player_y = ny;
            }
        } else {
            self.endurance = (self.endurance + 0.0005).min(1.0);
        }

        // Slow needs progression
        self.hunger = (self.hunger + 0.00001).min(1.0);
        self.thirst = (self.thirst + 0.000015).min(1.0);
        self.fatigue = (self.fatigue + 0.000006).min(1.0);

        // Update zombies
        let mut nearby_threat = 0.0f32;
        let px = self.player_x;
        let py = self.player_y;
        let pz = self.player_z;
        let mut player_damage = 0.0f32;
        let mut bite_sound = None;

        for z in &mut self.zombies {
            if z.hit_flash > 0 {
                z.hit_flash -= 1;
            }
            if z.attack_cooldown > 0 {
                z.attack_cooldown -= 1;
            }
            if z.state == ZombieStateKind::Dead || z.z != pz {
                continue;
            }
            if z.state == ZombieStateKind::StaggerBack {
                if z.state_ticks > 0 {
                    z.state_ticks -= 1;
                } else {
                    z.state = ZombieStateKind::Lunge;
                }
                continue;
            }
            let dx = px - z.x;
            let dy = py - z.y;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < 10.0 && alive {
                nearby_threat += (10.0 - dist) * 0.05;
                if dist > 0.001 {
                    z.facing_x = dx / dist;
                    z.facing_y = dy / dist;
                }
                if dist < 0.95 {
                    z.state = ZombieStateKind::Attack;
                    if z.attack_cooldown == 0 {
                        z.attack_cooldown = 55;
                        player_damage += 14.0;
                        bite_sound = Some((z.x, z.y));
                    }
                } else {
                    z.state = ZombieStateKind::Lunge;
                    let spd = if z.sprinter {
                        ZOMBIE_SPRINTER_SPEED
                    } else {
                        ZOMBIE_WALK_SPEED
                    };
                    let nx = z.x + z.facing_x * spd * dt;
                    let ny = z.y + z.facing_y * spd * dt;
                    let cur = (z.x.floor() as i32, z.y.floor() as i32);
                    let tx = (nx.floor() as i32, cur.1);
                    if tx == cur || col.can_step(cur, tx, z.z) {
                        z.x = nx;
                    }
                    let cur = (z.x.floor() as i32, z.y.floor() as i32);
                    let ty = (cur.0, ny.floor() as i32);
                    if ty == cur || col.can_step(cur, ty, z.z) {
                        z.y = ny;
                    }
                }
            } else {
                z.state = ZombieStateKind::Idle;
            }
        }

        if player_damage > 0.0 && alive {
            self.body_damage.overall_body_health =
                (self.body_damage.overall_body_health - player_damage).max(0.0);
            if let Some((bx, by)) = bite_sound {
                self.emit_sound("event:/Zombie/Bite", bx, by, 1.0);
            }
        }

        self.panic = if nearby_threat > 0.0 {
            (self.panic + nearby_threat * 0.02).min(1.0)
        } else {
            (self.panic - 0.002).max(0.0)
        };
    }

    /// Take and clear sound events emitted since the last call (consumed by `zomboid-audio`).
    pub fn drain_sound_events(&mut self) -> Vec<SoundEventSnapshot> {
        std::mem::take(&mut self.pending_sounds)
    }

    /// Ambient light curve by time of day (day 1.0, night 0.25).
    pub fn ambient_light(&self) -> f32 {
        let h = self.game_time.time_of_day;
        if (7.0..=19.0).contains(&h) {
            1.0
        } else if (5.0..7.0).contains(&h) {
            0.25 + 0.75 * ((h - 5.0) / 2.0)
        } else if (19.0..22.0).contains(&h) {
            1.0 - 0.75 * ((h - 19.0) / 3.0)
        } else {
            0.25
        }
    }

    /// Build a read-only `GameSnapshot` for `zomboid-render`, `zomboid-ui`, `zomboid-audio`, and `zomboid-ctl`.
    pub fn snapshot(&self) -> GameSnapshot {
        let mut moodles = Vec::new();
        if self.hunger > 0.25 {
            moodles.push(MoodleSnapshot {
                id: "Hungry".into(),
                level: ((self.hunger * 4.0).ceil() as i32).clamp(1, 4),
            });
        }
        if self.thirst > 0.25 {
            moodles.push(MoodleSnapshot {
                id: "Thirst".into(),
                level: ((self.thirst * 4.0).ceil() as i32).clamp(1, 4),
            });
        }
        if self.endurance < 0.75 {
            moodles.push(MoodleSnapshot {
                id: "Endurance".into(),
                level: (((1.0 - self.endurance) * 4.0).ceil() as i32).clamp(1, 4),
            });
        }
        if self.panic > 0.2 {
            moodles.push(MoodleSnapshot {
                id: "Panic".into(),
                level: ((self.panic * 4.0).ceil() as i32).clamp(1, 4),
            });
        }
        let inv_weight: f32 = self.inventory.iter().map(|i| i.weight).sum();
        let equipped_primary = self
            .equipped_primary
            .and_then(|idx| self.inventory.get(idx))
            .map(|i| i.full_type.clone());

        GameSnapshot {
            tick: self.tick,
            speed: self.speed,
            paused: self.speed == 0,
            time: TimeSnapshot {
                day: self.game_time.day,
                month: self.game_time.month,
                year: self.game_time.year,
                time_of_day: self.game_time.time_of_day,
                world_age_hours: self.game_time.get_world_age_hours(),
                nights_survived: self.game_time.nights_survived,
            },
            climate: ClimateSnapshot {
                ambient_light: self.ambient_light(),
                temperature_c: 21.0,
                rain_intensity: 0.0,
                fog_intensity: 0.0,
                wind_intensity: 0.1,
            },
            player: PlayerSnapshot {
                x: self.player_x,
                y: self.player_y,
                z: self.player_z,
                facing_x: self.facing_x,
                facing_y: self.facing_y,
                moving: self.move_dx.abs() > 0.01 || self.move_dy.abs() > 0.01,
                sprinting: self.sprinting,
                sneaking: self.sneaking,
                aiming: self.aiming,
                attacking: self.attacking_ticks > 0,
                attack_cooldown: self.attack_cooldown,
                dead: self.body_damage.overall_body_health <= 0.0,
                health: self.body_damage.overall_body_health,
                endurance: self.endurance,
                fatigue: self.fatigue,
                hunger: self.hunger,
                thirst: self.thirst,
                panic: self.panic,
                stress: self.stress,
                body_temp_c: self.body_temp_c,
                equipped_primary,
                moodles,
                inventory: ContainerSnapshot {
                    id: "player".into(),
                    label: "Inventory".into(),
                    x: self.player_x.floor() as i32,
                    y: self.player_y.floor() as i32,
                    z: self.player_z,
                    capacity: 50.0,
                    weight: inv_weight,
                    items: self.inventory.clone(),
                },
            },
            zombies: self
                .zombies
                .iter()
                .map(|z| ZombieSnapshot {
                    id: z.id,
                    x: z.x,
                    y: z.y,
                    z: z.z,
                    facing_x: z.facing_x,
                    facing_y: z.facing_y,
                    health: z.health,
                    max_health: z.max_health,
                    state: z.state,
                    sprinter: z.sprinter,
                    hit_flash: z.hit_flash,
                })
                .collect(),
            containers: self.containers.clone(),
            sound_events: self.pending_sounds.clone(),
        }
    }
}
