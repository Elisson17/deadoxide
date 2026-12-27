//! The player and the corpse it drags: IsoDeadBody.Grappled makes the corpse a zombie again only to be dragged, and each
//! tick one side is told what the other did (`grapple::Grapple`).
//!
//! NOT PORTED: a corpse taken out of a container or thrown; the attached items; a corpse in the save while it is held
//! comes back as a zombie that only stands (the original saves it so too).
use super::*;
use zomboid_engine::zombie::characters::grapple::{Dragged, Party};
use zomboid_engine::zombie::iso::objects::iso_dead_body::IsoDeadBody;
use zomboid_engine::zombie::lua::exposed_doors::WorldRequest;
use zomboid_scene::sim::GameClock;

#[derive(Default)]
pub(super) struct Dragging {
    /// The corpse a script asked to pick up: its `place` and the shared grapple type
    asked: Option<([f32; 4], String)>,
    /// The slot of the zombie that is the held corpse
    slot: Option<usize>,
    /// The interact key went down (since the last tick; while a corpse was dragged)
    key: [bool; 2],
}

impl DesktopPlayer {
    /// IsoGameCharacter.pickUpCorpse; the corpse stands up with those that wake
    pub(crate) fn ask_corpse(&mut self, place: [f32; 4], kind: String) {
        self.combat.dragging.asked = Some((place, kind));
    }

    /// zombie.characters.IsoPlayer.updateInternal2: the interact key, once up again, lets go of the held corpse.
    /// `true`: the key is the corpse's
    pub(crate) fn corpse_key(&mut self, down: bool) -> bool {
        let g = self.controller.grapple();
        let (held, free) = (g.grappling, g.is_dragging_corpse() && !g.picking_up_body);
        let [was, asks] = self.combat.dragging.key;
        let asks = held && (asks || free && down && !was);
        let lets_go = asks && !down;
        if lets_go {
            self.controller.let_go_of_corpse();
        }
        self.combat.dragging.key = [down, asks && !lets_go];
        held
    }

    /// zombie.iso.objects.IsoDeadBody.Grappled of the corpse asked for: the slot of the zombie it became
    pub(super) fn grab_corpse(
        &mut self,
        scene: &Scene,
        zombies: &mut Vec<Zombie>,
        clock: Option<&GameClock>,
    ) -> Option<usize> {
        let (place, kind) = self.combat.dragging.asked.take()?;
        let [x, y] = [place[0], place[1]].map(|v| (v.floor() as i32).div_euclid(8));
        let body = scene.corpses((x, y)).find(|b| b.place() == place).cloned();
        let Some(body) = body.filter(|b| !b.fake_dead) else {
            log::warn!("no corpse at {place:?} to pick up");
            return None;
        };
        if !self.controller.can_grapple_corpse() {
            self.controller.grapple_mut().reject();
            return None;
        }
        self.sync_combat_world(scene, false);
        let hours = Self::inventory_clock(clock).get_world_age_hours();
        let slot = (self.stand_to_be_dragged(scene, zombies, body, hours, &kind))
            .and_then(|(a, party)| Ok((self.insert_population_actor(zombies, a)?, party)));
        let (slot, party) = match slot {
            Ok(made) => made,
            Err(e) => {
                log::warn!("the corpse at {place:?} was not picked up: {e}");
                return None;
            }
        };
        self.controller.grapple_corpse(party, &kind);
        self.combat.dragging.slot = Some(slot);
        self.combat.eatable.resting(|c| c.place != place);
        let at = [place[0], place[1], place[2]].map(|v| v.floor() as i32);
        let at = (at[0], at[1], at[2]);
        crate::session_ui::push_world_requests(vec![WorldRequest::RemoveCorpse { at, place }]);
        Some(slot)
    }

    /// IsoDeadBody.reanimateZombieForGrapple, then BaseGrappleable.Grappled of the zombie
    fn stand_to_be_dragged(
        &mut self,
        scene: &Scene,
        zombies: &[Zombie],
        body: IsoDeadBody,
        hours: f64,
        kind: &str,
    ) -> Result<(IsoZombie, Party), String> {
        let skeleton = body.was_skeleton;
        let mut actor = self.reanimate(scene, zombies, body, hours)?;
        actor.sp.landing.fake_dead = false;
        actor.sp.reanimate = false;
        actor.crawling = false;
        actor.sp.can_walk = true;
        actor.on_floor = true;
        let m = &actor.character.moving;
        let own = Party {
            position: [m.x, m.y, m.z],
            forward: actor.character.forward_direction,
            on_floor: true,
            fall_on_front: actor.sp.fall_on_front,
            skeleton,
            ..Party::default()
        };
        let mut dragged = Box::<Dragged>::default();
        dragged.grapple.own = own.clone();
        let by = "zombie.characters.IsoPlayer_0";
        dragged.grapple.grappled(by, kind);
        actor.sp.dragged = Some(dragged);
        Ok((actor, own))
    }

    /// Before the player's tick: where the held corpse is now
    pub(crate) fn look_at_dragged(&mut self) {
        let Some(slot) = self.combat.dragging.slot else {
            return;
        };
        let actor = self.combat.actors.get(slot).and_then(Option::as_ref);
        let held = actor.filter(|a| !a.sp.died_body && !a.sp.population_virtualization_pending);
        let grapple = self.controller.grapple_mut();
        match held.and_then(|a| a.sp.dragged.as_ref()) {
            Some(d) if d.grapple.being_grappled => grapple.other = d.grapple.own.clone(),
            _ => {
                grapple.let_go_of_grappled("GrappledDied");
                grapple.let_go = None;
                self.combat.dragging.slot = None;
            }
        }
    }

    /// After the player's tick: what its animation did to the held corpse
    pub(crate) fn lead_dragged(&mut self) -> Result<(), String> {
        let Some(slot) = self.combat.dragging.slot else {
            return Ok(());
        };
        let grapple = self.controller.grapple_mut();
        let sets = std::mem::take(&mut grapple.target_sets);
        let let_go = grapple.let_go.take();
        let Some(actor) = self.combat.actors.get_mut(slot).and_then(Option::as_mut) else {
            return Ok(());
        };
        for (name, value) in sets {
            actor.sp_set_string(&name, &value)?;
        }
        let Some(d) = actor.sp.dragged.as_mut() else {
            return Ok(());
        };
        if let Some(result) = let_go {
            d.grapple.grappler_let_go(&result);
            self.combat.dragging.slot = None;
        } else {
            d.grapple.follow_grappler(self.controller.grapple());
        }
        Ok(())
    }
}
