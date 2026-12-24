//! The game's one IsoPlayer. The client's simulated player (`characters::player_runtime::LocalPlayer`, which runs the
//! port of IsoPlayer.update: movement, stats, body damage, moodles) owns the character's state; the menu session's
//! `players[0]` (`IsoPlayerObject`, which the Lua UI reads) takes it over once per frame, before the session's
//! UIManager.update and render, where the original's UI reads the IsoPlayer its update just changed.
//!
//! Ownership restructured, values kept: the fields are the same types on both sides (Stats, BodyDamage,
//! CharacterTraits, Xp, Moodles, Nutrition, IsoMovingObject's position and direction). What a frame of the session (a
//! finished meal, a treatment, a Lua write) changes in the stats, the nutrition, what a food does to the body, the body
//! parts, the experience and the traits goes back as `PlayerChanges`, which the simulated player takes before its next
//! update. NOT PORTED: a Lua write to any other of these fields is replaced by the simulated player's value at the next frame; the inventory stays two models (the session's ItemContainer from the save, the
//! simulated player's PlayerInventory).
use super::client_boot::MenuSession;
use super::exposed_doors::{BehaviorResult, WorldRequest};
use super::exposed_player::IsoPlayerObject;
use crate::zombie::characters::body_damage::body_damage::BodyDamage;
use crate::zombie::characters::body_damage::body_part::BodyPart;
use crate::zombie::characters::body_damage::body_part_type;
use crate::zombie::characters::body_damage::nutrition::Nutrition;
use crate::zombie::characters::body_damage::thermoregulator::ClothingLayer;
use crate::zombie::characters::iso_game_character::Xp;
use crate::zombie::characters::live_body::MedicineEffects;
use crate::zombie::characters::moodles::moodles::Moodles;
use crate::zombie::characters::player_runtime::LocalPlayer;
use crate::zombie::characters::stats::{Stats, ALL_STATS};
use crate::zombie::characters::traits::character_traits::CharacterTraits;
use crate::zombie::inventory::inventory_item::{InventoryItem, ItemKind};
use crate::zombie::inventory::item_picker_roll::{script_complex, script_float, script_str};
use crate::zombie::inventory::runtime::clothing::{covered_parts, parse_blood_location};
use crate::zombie::iso::iso_object::ObjectKind;
use crate::zombie::iso::iso_object_picker::ClickObjects;
use crate::zombie::scripting::item::Item;
use std::collections::BTreeMap;
use std::rc::Rc;

/// The simulated player's fields the session's IsoPlayer takes over, as of one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct SimulatedPlayerState {
    pub stats: Stats,
    pub body_damage: BodyDamage,
    /// IsoGameCharacter.health
    pub health: f32,
    pub nutrition: Nutrition,
    pub action_calories_modifier: Option<f32>,
    pub effects: MedicineEffects,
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
            health: p.base.health,
            nutrition: p.nutrition,
            action_calories_modifier: p.action_calories_modifier,
            effects: p.effects,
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
    /// what each thermal node wears, when it is not what the simulated player's nodes have
    pub clothing: Option<WornLayers>,
    /// the body parts that changed, by index: as they were and as they are
    pub parts: Vec<(usize, BodyPart, BodyPart)>,
    /// the experience and the skill levels, as they were and as they are
    pub xp: Option<(Xp, Xp)>,
    pub traits: Option<CharacterTraits>,
    /// the medicines, as they were and as they are
    pub effects: Option<(MedicineEffects, MedicineEffects)>,
}

/// By node (body part index), in the order worn.
pub type WornLayers = BTreeMap<usize, Vec<ClothingLayer>>;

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
        if let Some((before, now)) = &self.xp {
            p.xp.take_changes(before, now);
        }
        if let Some((before, now)) = &self.effects {
            p.effects.take_changes(before, now);
        }
        if let Some(traits) = &self.traits {
            p.traits.clone_from(traits);
        }
        let b = &mut p.body_damage;
        for (i, before, now) in &self.parts {
            if let Some(part) = b.body_parts.get_mut(*i) {
                part.take_changes(before, now);
            }
        }
        b.pain_reduction += self.body[0];
        b.cold_reduction += self.body[1];
        b.health_from_food_timer = (b.health_from_food_timer + self.body[2]).max(0.0);
        p.action_calories_modifier = self.action_calories_modifier;
        if let (Some(target), Some(t)) = (self.metabolic_target, &mut b.thermoregulator) {
            t.set_metabolic_target(target);
        }
        if let (Some(worn), Some(t)) = (&self.clothing, &mut b.thermoregulator) {
            for (part, node) in &mut t.nodes {
                node.clothing = worn.get(part).cloned().unwrap_or_default();
            }
        }
    }
}

/// The nodes' `clothing` lists as they are.
fn layers(b: &BodyDamage) -> WornLayers {
    let nodes = b.thermoregulator.iter().flat_map(|t| &t.nodes);
    nodes
        .filter(|(_, n)| !n.clothing.is_empty())
        .map(|(part, n)| (*part, n.clothing.clone()))
        .collect()
}

/// zombie.characters.BodyDamage.Thermoregulator.updateClothing for one worn item: `out` is the nodes' lists. An item
/// without a script, or that does not cover the nodes the way the original can read, adds nothing.
fn add_layers(out: &mut WornLayers, nodes: usize, item: &InventoryItem, script: &Item) {
    let (insulation, windresistance) = (
        script_float(script, "insulation"),
        script_float(script, "windresist"),
    );
    // `getVisual()` is null without a ClothingItem
    if !matches!(item.kind, ItemKind::Clothing(..))
        || script_str(script, "clothingItem").is_none()
        || !(insulation > 0.0 || windresistance > 0.0)
    {
        return;
    }
    let ItemKind::Clothing(saved, _) = &item.kind else {
        return;
    };
    let holes = item.visual.as_ref().and_then(|v| v.holes);
    let layer = |part: usize| ClothingLayer {
        insulation,
        windresistance,
        wetness: saved.wetness,
        condition: item.condition as f32 / item.condition_max as f32 * 100.0,
        has_hole: holes.is_some_and(|h| h[part] != 0),
    };
    let covered = script_complex(script, "bloodlocation")
        .and_then(|v| covered_parts(&parse_blood_location(v)).ok())
        .unwrap_or_default();
    let mut added = false;
    for part in covered.into_iter().filter(|p| *p < nodes) {
        added = true;
        out.entry(part).or_default().push(layer(part));
    }
    let at = script_complex(script, "bodylocation").map(|v| crate::java::trim(v).to_lowercase());
    if !added && matches!(at.as_deref(), Some("base:hat" | "base:mask")) {
        let head = body_part_type::HEAD;
        out.entry(head).or_default().push(layer(head));
    }
}

impl MenuSession {
    /// What `players[0]` wears, by thermal node.
    fn worn_layers(&self, p: &Rc<IsoPlayerObject>, nodes: usize) -> WornLayers {
        let mut out = WornLayers::new();
        let client = self.lm.statics.state.client.borrow().clone();
        let Some(shared) = client.as_ref().and_then(|c| c.shared.get()) else {
            return out;
        };
        let mut add = |item: &InventoryItem| {
            if let Some(script) = shared.scripts.item(&item.full_type) {
                add_layers(&mut out, nodes, item, script);
            }
        };
        let ip = p.player.borrow();
        for (_, i) in &ip.worn_items {
            if let Some(Some(item)) = ip.character.saved_items.get(*i) {
                add(item);
            }
        }
        drop(ip);
        for (_, item) in &p.away.borrow().worn {
            // an item that left every container is worn no more
            let _ = super::item_place::read_item(item, |i| {
                add(i);
                Ok(())
            });
        }
        out
    }

    /// The world scene's list of what is under the cursor, with those of its squares the player has seen.
    pub fn follow_pick(&self, under: ClickObjects, seen: Vec<(i32, i32, i32)>) {
        let mut pick = self.lm.statics.state.pick.borrow_mut();
        pick.under = under;
        pick.seen.extend(seen);
    }

    /// Doors and windows the world scene changed by itself since the last frame: square, object index, the object as
    /// it is.
    pub fn follow_doors(&self, doors: &[((i32, i32, i32), usize, ObjectKind)]) {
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
        super::container_follow::changed_containers(&self.lm.statics);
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
        let nodes = taken.body_damage.thermoregulator.as_ref();
        let clothing = nodes.map(|t| self.worn_layers(p, t.nodes.len()));
        let before = &taken.body_damage.body_parts;
        let parts = (before.iter().zip(&c.body_damage.body_parts).enumerate())
            .filter(|(_, (before, now))| before != now)
            .map(|(i, (before, now))| (i, before.clone(), now.clone()));
        let effects = MedicineEffects {
            sleeping_pills: ip.sleeping_pills,
            ..MedicineEffects::of(c)
        };
        let changes = PlayerChanges {
            stats: std::array::from_fn(|i| by(c.stats.values[i], taken.stats.values[i])),
            nutrition: std::array::from_fn(|i| by(n[i], n0[i])),
            body: std::array::from_fn(|i| by(b[i], b0[i])),
            action_calories_modifier: super::timed_action::calories_modifier(p),
            metabolic_target: target(&c.body_damage)
                .filter(|now| target(&taken.body_damage).is_none_or(|before| *now > before)),
            clothing: clothing.filter(|worn| *worn != layers(&taken.body_damage)),
            parts: parts.collect(),
            xp: (c.xp != taken.xp).then(|| (taken.xp.clone(), c.xp.clone())),
            traits: (c.traits != taken.traits).then(|| c.traits.clone()),
            effects: (effects != taken.effects).then_some((taken.effects, effects)),
        };
        if changes.metabolic_target.is_some()
            || changes.clothing.is_some()
            || !changes.parts.is_empty()
            || changes.xp.is_some()
            || changes.traits.is_some()
            || changes.effects.is_some()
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
        let new_wounds;
        {
            let mut ip = p.player.borrow_mut();
            let c = &mut ip.character;
            let female = c.descriptor.as_ref().is_some_and(|d| d.female);
            new_wounds =
                c.body_damage.wound_models(female) != live.body_damage.wound_models(female);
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
            live.effects.give(c);
            ip.nutrition = live.nutrition;
            ip.sleeping_pills = live.effects.sleeping_pills;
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
        p.health.set(live.health);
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
        // the hit that made the wound fires it (addBlood, addHole); so does Bandages.update's change of clothes here
        if new_wounds {
            let me = state.iso_players.borrow().first().cloned().flatten();
            if let Some(me) = me {
                self.fire("OnClothingUpdated", &[me])?;
            }
        }
        Ok(())
    }
}
