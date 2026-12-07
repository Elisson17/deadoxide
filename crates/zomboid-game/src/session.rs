//! Live 60 Hz `GameSession` tying `zomboid-engine` (`GameTime`, `BodyDamage`) and `zomboid-scene`
//! (`Collision`, dynamic doors) together with live zombies, melee combat, player inventory, and
//! nearby loot containers.
use crate::commands::GameCommand;
use crate::snapshot::{
    BodyPartSnapshot, ClimateSnapshot, ContainerSnapshot, GameSnapshot, ItemSnapshot,
    MoodleSnapshot, PlayerSnapshot, SoundEventSnapshot, TimeSnapshot, ZombieSnapshot,
    ZombieStateKind,
};
use zomboid_engine::zombie::characters::body_damage::body_damage::BodyDamage;
use zomboid_engine::zombie::characters::body_damage::body_part_type;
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
    climate: ClimateSnapshot,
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
        let climate = compute_climate(&game_time);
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
            climate,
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

    /// Reconstruct a `GameSession` from a serialized `GameSnapshot`.
    pub fn from_snapshot(snap: &GameSnapshot) -> Self {
        let mut session = Self::new(snap.player.x, snap.player.y, snap.player.z);
        session.tick = snap.tick;
        session.speed = snap.speed;
        session.game_time.day = snap.time.day;
        session.game_time.month = snap.time.month;
        session.game_time.year = snap.time.year;
        session.game_time.time_of_day = snap.time.time_of_day;
        session.game_time.nights_survived = snap.time.nights_survived;
        session.game_time.set_minutes_stamp();
        session.climate = snap.climate.clone();

        session.facing_x = snap.player.facing_x;
        session.facing_y = snap.player.facing_y;
        session.sprinting = snap.player.sprinting;
        session.sneaking = snap.player.sneaking;
        session.aiming = snap.player.aiming;
        session.attack_cooldown = snap.player.attack_cooldown;
        session.body_damage.overall_body_health = snap.player.health;
        session.endurance = snap.player.endurance;
        session.fatigue = snap.player.fatigue;
        session.hunger = snap.player.hunger;
        session.thirst = snap.player.thirst;
        session.panic = snap.player.panic;
        session.stress = snap.player.stress;
        session.body_temp_c = snap.player.body_temp_c;

        let equipped_idx = snap.player.inventory.items.iter().position(|i| i.equipped);
        session.replace_inventory(snap.player.inventory.items.clone(), equipped_idx);
        session.containers = snap.containers.clone();
        session.zombies = snap
            .zombies
            .iter()
            .map(|z| LiveZombie {
                id: z.id,
                x: z.x,
                y: z.y,
                z: z.z,
                facing_x: z.facing_x,
                facing_y: z.facing_y,
                health: z.health,
                max_health: z.max_health,
                state: z.state,
                state_ticks: 0,
                sprinter: z.sprinter,
                hit_flash: z.hit_flash,
                attack_cooldown: 0,
            })
            .collect();
        session.next_zombie_id = snap.zombies.iter().map(|z| z.id).max().unwrap_or(0) + 1;
        session.pending_sounds = snap.sound_events.clone();
        session
    }

    pub(crate) fn alloc_item_id(&mut self) -> i32 {
        let id = self.next_item_id;
        self.next_item_id += 1;
        id
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn set_stats(
        &mut self,
        endurance: f32,
        fatigue: f32,
        hunger: f32,
        thirst: f32,
        panic: f32,
        stress: f32,
        body_temp_c: f32,
    ) {
        self.endurance = endurance.clamp(0.0, 1.0);
        self.fatigue = fatigue.clamp(0.0, 1.0);
        self.hunger = hunger.clamp(0.0, 1.0);
        self.thirst = thirst.clamp(0.0, 1.0);
        self.panic = panic.clamp(0.0, 1.0);
        self.stress = stress.clamp(0.0, 1.0);
        self.body_temp_c = body_temp_c.clamp(20.0, 42.0);
    }

    pub(crate) fn replace_inventory(
        &mut self,
        items: Vec<ItemSnapshot>,
        equipped_primary: Option<usize>,
    ) {
        let max_id = items
            .iter()
            .map(|i| i.id)
            .max()
            .unwrap_or(self.next_item_id);
        if max_id >= self.next_item_id {
            self.next_item_id = max_id + 1;
        }
        self.inventory = items;
        self.equipped_primary = equipped_primary.filter(|&idx| idx < self.inventory.len());
    }

    /// Recompute `ClimateSnapshot` from the current `GameTime` calendar & clock.
    pub fn refresh_climate(&mut self) {
        self.climate = compute_climate(&self.game_time);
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
                            // Bandage the most severely bleeding or injured body part.
                            if let Some(part) = self
                                .body_damage
                                .body_parts
                                .iter_mut()
                                .filter(|p| p.bleeding || p.health < 100.0)
                                .min_by(|a, b| {
                                    b.bleeding
                                        .cmp(&a.bleeding)
                                        .then_with(|| a.health.total_cmp(&b.health))
                                })
                            {
                                part.bandaged = true;
                                part.bleeding = false;
                                part.is_bleeding_stemmed = true;
                                part.bandage_life = 10.0;
                                part.health = (part.health + heal).min(100.0);
                            }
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
            GameCommand::SaveGame { path } => {
                let _ = self.save_snapshot_json(std::path::Path::new(&path));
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
        // Game clock: respect `minutes_per_day` (default 60 min/day = 2.5 min/hour; 30 min/day = 75s/hour)
        let mins_per_day = self.game_time.minutes_per_day.max(1.0);
        let secs_per_game_hour = (mins_per_day * 60.0) / 24.0;
        let dt_hours = (1.0 / TICK_HZ) / secs_per_game_hour;
        self.game_time.time_of_day += dt_hours;
        if self.game_time.time_of_day >= 24.0 {
            self.game_time.time_of_day -= 24.0;
            self.game_time.day += 1;
            self.game_time.nights_survived += 1;
            let days_in_month = days_in_month(self.game_time.month);
            if self.game_time.day >= days_in_month {
                self.game_time.day = 0;
                self.game_time.month += 1;
                if self.game_time.month >= 12 {
                    self.game_time.month = 0;
                    self.game_time.year += 1;
                }
            }
        }
        self.game_time.set_minutes_stamp();
        self.climate = compute_climate(&self.game_time);

        // Gentle player body thermoregulation toward 37°C with ambient influence.
        let ambient_delta = if self.climate.temperature_c < 5.0 {
            (self.climate.temperature_c - 5.0) * 0.04
        } else if self.climate.temperature_c > 32.0 {
            (self.climate.temperature_c - 32.0) * 0.05
        } else {
            0.0
        };
        let target_body_temp = (37.0 + ambient_delta).clamp(34.0, 39.5);
        self.body_temp_c += (target_body_temp - self.body_temp_c) * 0.0005;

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
            // Apply wound & bleeding state to a specific `BodyPart` from `zomboid-engine`.
            const TARGET_PARTS: [usize; 8] = [
                body_part_type::FORE_ARM_L,
                body_part_type::FORE_ARM_R,
                body_part_type::HAND_L,
                body_part_type::HAND_R,
                body_part_type::UPPER_ARM_L,
                body_part_type::UPPER_ARM_R,
                body_part_type::TORSO_UPPER,
                body_part_type::NECK,
            ];
            let part_idx = TARGET_PARTS[(self.tick as usize) % TARGET_PARTS.len()];
            if let Some(part) = self.body_damage.body_parts.get_mut(part_idx) {
                let mod_dmg =
                    player_damage * (0.6 + body_part_type::get_damage_modifyer(part.index));
                part.health = (part.health - mod_dmg).max(0.0);
                part.scratched = true;
                part.bleeding = true;
                part.is_bleeding_stemmed = false;
                part.bleeding_time = (part.bleeding_time
                    + 4.0 * body_part_type::get_bleeding_time_modifyer(part.index))
                .min(20.0);
                part.additional_pain =
                    (part.additional_pain + self.body_damage.initial_scratch_pain).min(100.0);
            }
            if let Some((bx, by)) = bite_sound {
                self.emit_sound("event:/Zombie/Bite", bx, by, 1.0);
            }
        }

        // Tick per-part bleeding, bandaging, and pain decay.
        if alive {
            let mut bleed_hp_loss = 0.0f32;
            for part in &mut self.body_damage.body_parts {
                if part.bleeding && !part.bandaged && !part.is_bleeding_stemmed {
                    let neck_mult = if part.index as usize == body_part_type::NECK {
                        3.0
                    } else {
                        1.0
                    };
                    let loss = 0.008 * neck_mult;
                    part.health = (part.health - loss).max(0.0);
                    bleed_hp_loss += loss * 0.5;
                    part.bleeding_time = (part.bleeding_time - 0.0005).max(0.0);
                    if part.bleeding_time <= 0.0 {
                        part.bleeding = false;
                    }
                } else if part.bandaged {
                    part.bleeding = false;
                    part.bandage_life = (part.bandage_life - 0.0002).max(0.0);
                    part.health = (part.health + 0.002).min(100.0);
                    if part.bandage_life <= 0.0 {
                        part.bandaged = false;
                    }
                }
                if part.additional_pain > 0.0 {
                    part.additional_pain = (part.additional_pain - 0.005).max(0.0);
                }
            }
            if bleed_hp_loss > 0.0 {
                self.body_damage.overall_body_health =
                    (self.body_damage.overall_body_health - bleed_hp_loss).max(0.0);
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

    /// Current computed `ClimateSnapshot` for the session's `GameTime`.
    pub fn climate_snapshot(&self) -> ClimateSnapshot {
        self.climate.clone()
    }

    /// Ambient light curve by time of day & season (day 1.0, night 0.20).
    pub fn ambient_light(&self) -> f32 {
        compute_ambient_light(self.game_time.time_of_day, self.game_time.month)
    }

    /// Number of currently bleeding body parts from `BodyDamage`.
    pub fn bleeding_parts(&self) -> i32 {
        self.body_damage.get_num_parts_bleeding()
    }

    /// Aggregate pain score across all 17 `BodyPart`s (0..=100+).
    pub fn total_pain(&self) -> f32 {
        self.body_damage
            .body_parts
            .iter()
            .map(|p| {
                let wound_pain =
                    (100.0 - p.health).max(0.0) * body_part_type::get_pain_modifyer(p.index);
                wound_pain + p.additional_pain
            })
            .sum()
    }

    /// Serializable snapshot of all 17 `BodyDamage` body parts (health, bleeding, wounds, pain).
    pub fn body_parts_snapshot(&self) -> Vec<BodyPartSnapshot> {
        self.body_damage
            .body_parts
            .iter()
            .map(|p| {
                let idx = body_part_type::from_index(p.index);
                let name = body_part_type::BODY_PART_TYPES[idx].0.to_string();
                let pain = (100.0 - p.health).max(0.0) * body_part_type::get_pain_modifyer(p.index)
                    + p.additional_pain;
                BodyPartSnapshot {
                    index: p.index,
                    name,
                    health: p.health,
                    bleeding: p.bleeding,
                    bandaged: p.bandaged,
                    scratched: p.scratched,
                    bitten: p.bitten,
                    deep_wounded: p.deep_wounded,
                    pain,
                }
            })
            .collect()
    }

    /// Build a read-only `GameSnapshot` for `zomboid-render`, `zomboid-ui`, `zomboid-audio`, and `zomboid-ctl`.
    pub fn snapshot(&self) -> GameSnapshot {
        let mut moodles = Vec::new();
        // PZ-authentic moodle thresholds:
        // Hungry: Peckish > 0.15, Hungry > 0.25, Very Hungry > 0.45, Starving > 0.70
        if let Some(level) = threshold_level(self.hunger, [0.15, 0.25, 0.45, 0.70]) {
            moodles.push(MoodleSnapshot {
                id: "Hungry".into(),
                level,
            });
        }
        // Thirst: Slightly Thirsty > 0.12, Thirsty > 0.25, Parched > 0.70, Dying of Thirst > 0.84
        if let Some(level) = threshold_level(self.thirst, [0.12, 0.25, 0.70, 0.84]) {
            moodles.push(MoodleSnapshot {
                id: "Thirst".into(),
                level,
            });
        }
        // Endurance (inverted): Moderate < 0.75, High < 0.50, Excessive < 0.25, Exhausted < 0.10
        if let Some(level) = threshold_level(1.0 - self.endurance, [0.25, 0.50, 0.75, 0.90]) {
            moodles.push(MoodleSnapshot {
                id: "Endurance".into(),
                level,
            });
        }
        // Tired: Drowsy > 0.60, Tired > 0.70, Very Tired > 0.80, Ridiculously Tired > 0.90
        if let Some(level) = threshold_level(self.fatigue, [0.60, 0.70, 0.80, 0.90]) {
            moodles.push(MoodleSnapshot {
                id: "Tired".into(),
                level,
            });
        }
        // Panic: Slight > 0.06, Panic > 0.30, Strong > 0.65, Extreme > 0.80
        if let Some(level) = threshold_level(self.panic, [0.06, 0.30, 0.65, 0.80]) {
            moodles.push(MoodleSnapshot {
                id: "Panic".into(),
                level,
            });
        }
        // Stress: Anxious > 0.25, Agitated > 0.50, Stressed > 0.75, Nervous Wreck > 0.90
        if let Some(level) = threshold_level(self.stress, [0.25, 0.50, 0.75, 0.90]) {
            moodles.push(MoodleSnapshot {
                id: "Stress".into(),
                level,
            });
        }
        // Bleeding from real `BodyDamage` parts (+1 severity if neck is bleeding)
        let bleeding_count = self.body_damage.get_num_parts_bleeding();
        if bleeding_count > 0 {
            let level =
                (bleeding_count + i32::from(self.body_damage.is_neck_bleeding())).clamp(1, 4);
            moodles.push(MoodleSnapshot {
                id: "Bleeding".into(),
                level,
            });
        }
        // Injured from `BodyDamage::overall_body_health`
        if let Some(level) = threshold_level(
            100.0 - self.body_damage.overall_body_health,
            [20.0, 40.0, 60.0, 75.0],
        ) {
            moodles.push(MoodleSnapshot {
                id: "Injured".into(),
                level,
            });
        }
        // Pain from `BodyDamage` parts
        if let Some(level) = threshold_level(self.total_pain(), [10.0, 20.0, 50.0, 75.0]) {
            moodles.push(MoodleSnapshot {
                id: "Pain".into(),
                level,
            });
        }
        // Temperature moodles
        if self.body_temp_c < 36.0 {
            if let Some(level) = threshold_level(37.0 - self.body_temp_c, [1.0, 1.5, 2.2, 3.0]) {
                moodles.push(MoodleSnapshot {
                    id: "Hypothermia".into(),
                    level,
                });
            }
        } else if self.body_temp_c > 38.0 {
            if let Some(level) = threshold_level(self.body_temp_c - 37.0, [1.0, 1.5, 2.0, 2.5]) {
                moodles.push(MoodleSnapshot {
                    id: "Hyperthermia".into(),
                    level,
                });
            }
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
            climate: self.climate.clone(),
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

fn days_in_month(month_zero_based: i32) -> i32 {
    match month_zero_based.rem_euclid(12) {
        0 | 2 | 4 | 6 | 7 | 9 | 11 => 31,
        1 => 28,
        _ => 30,
    }
}

fn threshold_level(value: f32, thresholds: [f32; 4]) -> Option<i32> {
    if value > thresholds[3] {
        Some(4)
    } else if value > thresholds[2] {
        Some(3)
    } else if value > thresholds[1] {
        Some(2)
    } else if value > thresholds[0] {
        Some(1)
    } else {
        None
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// PZ-authentic seasonal ambient light curve (0.20 night floor .. 1.0 full day).
pub(crate) fn compute_ambient_light(time_of_day: f32, month_zero_based: i32) -> f32 {
    const NIGHT_FLOOR: f32 = 0.20;
    let h = time_of_day.rem_euclid(24.0);
    let month_f = month_zero_based.rem_euclid(12) as f32;
    // +1.0 in July (month 6), -1.0 in January (month 0)
    let season = ((month_f - 6.0) * std::f32::consts::PI / 6.0).cos();
    let dawn_start = 6.5 - 1.0 * season;
    let dawn_end = dawn_start + 2.0;
    let dusk_start = 18.5 + 1.0 * season;
    let dusk_end = dusk_start + 2.5;

    let daylight = if h < dawn_start || h >= dusk_end {
        0.0
    } else if h < dawn_end {
        smoothstep(dawn_start, dawn_end, h)
    } else if h <= dusk_start {
        1.0
    } else {
        1.0 - smoothstep(dusk_start, dusk_end, h)
    };
    NIGHT_FLOOR + (1.0 - NIGHT_FLOOR) * daylight
}

/// Compute authentic Knox County, KY `ClimateSnapshot` from `GameTime` (month, day, time_of_day).
pub(crate) fn compute_climate(gt: &GameTime) -> ClimateSnapshot {
    // Monthly mean temperatures (°C) for Knox County, Kentucky (0=Jan .. 11=Dec)
    const MONTHLY_MEAN_C: [f32; 12] = [
        2.0, 4.5, 10.0, 15.5, 20.5, 25.0, 27.0, 26.5, 22.5, 16.0, 9.5, 3.5,
    ];
    let m0 = gt.month.rem_euclid(12) as usize;
    let m1 = (m0 + 1) % 12;
    let day_frac = (gt.day as f32 / days_in_month(gt.month) as f32).clamp(0.0, 1.0);
    let seasonal_mean = MONTHLY_MEAN_C[m0] * (1.0 - day_frac) + MONTHLY_MEAN_C[m1] * day_frac;

    // Diurnal temperature wave: coldest ~03:00 (-5.5°C), warmest ~15:00 (+5.5°C)
    let h = gt.time_of_day.rem_euclid(24.0);
    let diurnal = 5.5 * ((h - 9.0) * std::f32::consts::PI / 12.0).sin();

    // Slow deterministic multi-day airmass wave driven by world age
    let age_h = gt.get_world_age_hours() as f32;
    let airmass_delta = 2.0 * (age_h * 0.035).sin();
    let temperature_c = seasonal_mean + diurnal + airmass_delta;

    // Deterministic weather bands (wind, morning fog, occasional rain)
    let wind_intensity = (0.15 + 0.25 * (0.5 + 0.5 * (age_h * 0.11 + 0.7).sin())).clamp(0.0, 1.0);
    let dawn_fog = if (4.0..=8.5).contains(&h) {
        let peak = 1.0 - ((h - 6.0).abs() / 2.5).min(1.0);
        let fog_day = (0.5 + 0.5 * (gt.day as f32 * 1.7 + gt.month as f32).sin()).max(0.0);
        if fog_day > 0.65 {
            peak * (fog_day - 0.65) * 2.0
        } else {
            0.0
        }
    } else {
        0.0
    };
    let rain_wave = (age_h * 0.07 + 1.3).sin() * (age_h * 0.023).cos();
    let rain_intensity = if rain_wave > 0.62 {
        ((rain_wave - 0.62) / 0.38).clamp(0.0, 1.0)
    } else {
        0.0
    };

    ClimateSnapshot {
        ambient_light: compute_ambient_light(h, gt.month),
        temperature_c,
        rain_intensity,
        fog_intensity: dawn_fog.clamp(0.0, 1.0),
        wind_intensity,
    }
}
