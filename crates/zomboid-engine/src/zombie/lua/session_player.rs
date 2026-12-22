//! The game's one IsoPlayer. The client's simulated player (`characters::player_runtime::LocalPlayer`, which runs the
//! port of IsoPlayer.update: movement, stats, body damage, moodles) owns the character's state; the menu session's
//! `players[0]` (`IsoPlayerObject`, which the Lua UI reads) takes it over once per frame, before the session's
//! UIManager.update and render, where the original's UI reads the IsoPlayer its update just changed.
//!
//! Ownership restructured, values kept: the fields are the same types on both sides (Stats, BodyDamage,
//! CharacterTraits, Xp, Moodles, Nutrition, IsoMovingObject's position and direction). What a frame of the session (a
//! finished meal, a Lua write) changes in the stats, the nutrition and what a food does to the body goes back as
//! `PlayerChanges`, differences the simulated player adds before its next update. NOT PORTED: a Lua write to any other of
//! these fields is replaced by the simulated player's value at the next frame; the inventory stays two models (the session's ItemContainer from the save, the
//! simulated player's PlayerInventory).
use super::client_boot::MenuSession;
use super::exposed_doors::{BehaviorResult, WorldRequest};
use crate::zombie::characters::body_damage::body_damage::BodyDamage;
use crate::zombie::characters::body_damage::nutrition::Nutrition;
use crate::zombie::characters::iso_game_character::Xp;
use crate::zombie::characters::moodles::moodles::Moodles;
use crate::zombie::characters::player_runtime::LocalPlayer;
use crate::zombie::characters::stats::{Stats, ALL_STATS};
use crate::zombie::characters::traits::character_traits::CharacterTraits;
use crate::zombie::iso::iso_object::IsoDoor;

/// The simulated player's fields the session's IsoPlayer takes over, as of one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct SimulatedPlayerState {
    pub stats: Stats,
    pub body_damage: BodyDamage,
    pub nutrition: Nutrition,
    pub action_calories_modifier: Option<f32>,
    pub traits: CharacterTraits,
    pub xp: Xp,
    pub moodles: Moodles,
    /// IsoMovingObject x, y, z and `dir`
    pub position: (f32, f32, f32),
    pub dir: i32,
    /// IsoGameCharacter.forwardDirection
    pub forward: (f32, f32),
    pub asleep: bool,
    /// IsoGameCharacter.maxWeight
    pub max_weight: i32,
    pub sneaking: bool,
    /// IsoPlayer.isPlayerMoving, IsoGameCharacter.isRunning and isSprinting as they answer after the update
    pub player_moving: bool,
    pub running: bool,
    pub sprinting: bool,
    pub aiming: bool,
    /// IsoPlayer.pressedMovement, and the end of the walk Lua asked for last, by its number: the host sets both
    pub pressed_movement: bool,
    pub walk: Option<(u32, BehaviorResult)>,
}

impl SimulatedPlayerState {
    /// The state of the simulated player as it stands.
    pub fn of(p: &LocalPlayer) -> SimulatedPlayerState {
        let m = &p.base.moving;
        SimulatedPlayerState {
            stats: p.stats.clone(),
            body_damage: p.body_damage.clone(),
            nutrition: p.nutrition,
            action_calories_modifier: p.action_calories_modifier,
            traits: p.traits.clone(),
            xp: p.xp.clone(),
            moodles: p.moodles.clone(),
            position: (m.x, m.y, m.z),
            dir: m.dir,
            forward: (p.base.forward_direction.x, p.base.forward_direction.y),
            asleep: p.asleep,
            max_weight: p.max_weight,
            sneaking: p.sneaking,
            player_moving: p.player_moving,
            running: p.is_running(),
            sprinting: p.is_sprinting(),
            aiming: p.aiming,
            pressed_movement: false,
            walk: None,
        }
    }
}

/// What the session changed in its player since `sync_player`, as differences: the world scene may have updated the
/// simulated player in between.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerChanges {
    /// in the order of `Stats::values`
    pub stats: [f32; 24],
    /// calories, carbohydrates, proteins, lipids
    pub nutrition: [f32; 4],
    /// BodyDamage.painReduction, coldReduction and healthFromFoodTimer
    pub body: [f32; 3],
    /// the first timed action's `caloriesModifier`
    pub action_calories_modifier: Option<f32>,
    /// the Thermoregulator's metabolicTarget when the session raised it
    pub metabolic_target: Option<f32>,
}

fn nutrients(n: &Nutrition) -> [f32; 4] {
    [n.calories, n.carbohydrates, n.proteins, n.lipids]
}

fn meal_body(b: &BodyDamage) -> [f32; 3] {
    [b.pain_reduction, b.cold_reduction, b.health_from_food_timer]
}

fn target(b: &BodyDamage) -> Option<f32> {
    b.thermoregulator.as_ref().map(|t| t.metabolic_target)
}

impl PlayerChanges {
    pub fn apply(&self, p: &mut LocalPlayer) {
        for (stat, by) in ALL_STATS.iter().zip(self.stats) {
            if by != 0.0 {
                p.stats.add(*stat, by);
            }
        }
        let [calories, carbohydrates, proteins, lipids] = self.nutrition;
        let n = &mut p.nutrition;
        n.set_calories(n.calories + calories);
        n.set_carbohydrates(n.carbohydrates + carbohydrates);
        n.set_proteins(n.proteins + proteins);
        n.set_lipids(n.lipids + lipids);
        let b = &mut p.body_damage;
        b.pain_reduction += self.body[0];
        b.cold_reduction += self.body[1];
        b.health_from_food_timer = (b.health_from_food_timer + self.body[2]).max(0.0);
        p.action_calories_modifier = self.action_calories_modifier;
        if let (Some(target), Some(t)) = (self.metabolic_target, &mut b.thermoregulator) {
            t.set_metabolic_target(target);
        }
    }
}

impl MenuSession {
    /// Doors the world scene changed by itself since the last frame: square, object index, the door as it is.
    pub fn follow_doors(&self, doors: &[((i32, i32, i32), usize, IsoDoor)]) {
        for (at, index, door) in doors {
            if super::exposed_doors::follow_door(&self.lm.statics, *at, *index, door).is_err() {
                eprintln!(
                    "the session has another object where the scene changed the door at {at:?}"
                );
            }
        }
    }

    /// What this frame's Lua changed in the world, for the world scene.
    pub fn take_world_requests(&self) -> Vec<WorldRequest> {
        std::mem::take(&mut *self.lm.statics.state.world_requests.borrow_mut())
    }

    /// What this frame changed in `players[0]` against the state it took over; None when nothing.
    pub fn player_changes(&self, taken: &SimulatedPlayerState) -> Option<PlayerChanges> {
        // NaN (the original makes one from a food eaten twice) stays in the session
        let by = |now: f32, before: f32| {
            let d = now - before;
            if d.is_finite() {
                d
            } else {
                0.0
            }
        };
        let p = self.world_load.player0.as_ref()?;
        let ip = p.player.borrow();
        let c = &ip.character;
        let (n, n0) = (nutrients(&ip.nutrition), nutrients(&taken.nutrition));
        let (b, b0) = (meal_body(&c.body_damage), meal_body(&taken.body_damage));
        let changes = PlayerChanges {
            stats: std::array::from_fn(|i| by(c.stats.values[i], taken.stats.values[i])),
            nutrition: std::array::from_fn(|i| by(n[i], n0[i])),
            body: std::array::from_fn(|i| by(b[i], b0[i])),
            action_calories_modifier: super::timed_action::calories_modifier(p),
            metabolic_target: target(&c.body_damage)
                .filter(|now| target(&taken.body_damage).is_none_or(|before| *now > before)),
        };
        if changes.metabolic_target.is_some()
            || changes.action_calories_modifier != taken.action_calories_modifier
        {
            return Some(changes);
        }
        let mut all = changes
            .stats
            .iter()
            .chain(&changes.nutrition)
            .chain(&changes.body);
        all.any(|d| *d != 0.0).then_some(changes)
    }

    /// The session's `players[0]` takes over the simulated player's state, and its current square follows the new
    /// position (IsoPlayer.setCurrentSquareFromPosition over the session's loaded cell; null outside it). Nothing
    /// without a loaded player.
    pub fn sync_player(&mut self, live: &SimulatedPlayerState) -> Result<(), String> {
        let Some(p) = self.world_load.player0.clone() else {
            return Ok(());
        };
        {
            let mut ip = p.player.borrow_mut();
            let c = &mut ip.character;
            c.stats = live.stats.clone();
            c.body_damage = live.body_damage.clone();
            c.traits = live.traits.clone();
            c.xp = live.xp.clone();
            c.moving.x = live.position.0;
            c.moving.y = live.position.1;
            c.moving.z = live.position.2;
            c.moving.dir = live.dir;
            c.asleep = live.asleep;
            c.sneaking = live.sneaking;
            ip.nutrition = live.nutrition;
        }
        p.walk.forward.set(Some(live.forward));
        p.walk.pressed_movement.set(live.pressed_movement);
        if let Some((number, result)) = live.walk {
            if number == p.walk.number.get() {
                p.walk.result.set(result);
            }
        }
        *p.moodles.borrow_mut() = Some(live.moodles.clone());
        p.max_weight.set(live.max_weight);
        p.motion
            .set((live.player_moving, live.running, live.sprinting));
        p.is_aiming.set(live.aiming);
        let (x, y, z) = live.position;
        let current = {
            let g = self.world_load.grid.borrow();
            super::world_init_host::square_from_position(&g, x, y, z)?
        };
        let state = &self.lm.statics.state;
        p.set_current(
            current.map(|(x, y, z)| super::exposed_player::square_object(state, x, y, z)),
        );
        Ok(())
    }
}
