//! The game's one IsoPlayer. The client's simulated player (`characters::player_runtime::LocalPlayer`, which runs the
//! port of IsoPlayer.update: movement, stats, body damage, moodles) owns the character's state; the menu session's
//! `players[0]` (`IsoPlayerObject`, which the Lua UI reads) takes it over once per frame, before the session's
//! UIManager.update and render, where the original's UI reads the IsoPlayer its update just changed.
//!
//! Ownership restructured, values kept: the fields are the same types on both sides (Stats, BodyDamage,
//! CharacterTraits, Xp, Moodles, IsoMovingObject's position and direction). NOT PORTED: a write the Lua makes to one
//! of these fields is replaced by the simulated player's value at the next frame (the simulated player does not read
//! the session's object back); the inventory stays two models (the session's ItemContainer from the save, the
//! simulated player's PlayerInventory).
use super::client_boot::MenuSession;
use crate::zombie::characters::body_damage::body_damage::BodyDamage;
use crate::zombie::characters::iso_game_character::Xp;
use crate::zombie::characters::moodles::moodles::Moodles;
use crate::zombie::characters::player_runtime::LocalPlayer;
use crate::zombie::characters::stats::Stats;
use crate::zombie::characters::traits::character_traits::CharacterTraits;

/// The simulated player's fields the session's IsoPlayer takes over, as of one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct SimulatedPlayerState {
    pub stats: Stats,
    pub body_damage: BodyDamage,
    pub traits: CharacterTraits,
    pub xp: Xp,
    pub moodles: Moodles,
    /// IsoMovingObject x, y, z and `dir`
    pub position: (f32, f32, f32),
    pub dir: i32,
    pub asleep: bool,
    /// IsoGameCharacter.maxWeight
    pub max_weight: i32,
    pub sneaking: bool,
    /// IsoPlayer.isPlayerMoving, IsoGameCharacter.isRunning and isSprinting as they answer after the update
    pub player_moving: bool,
    pub running: bool,
    pub sprinting: bool,
}

impl SimulatedPlayerState {
    /// The state of the simulated player as it stands.
    pub fn of(p: &LocalPlayer) -> SimulatedPlayerState {
        let m = &p.base.moving;
        SimulatedPlayerState {
            stats: p.stats.clone(),
            body_damage: p.body_damage.clone(),
            traits: p.traits.clone(),
            xp: p.xp.clone(),
            moodles: p.moodles.clone(),
            position: (m.x, m.y, m.z),
            dir: m.dir,
            asleep: p.asleep,
            max_weight: p.max_weight,
            sneaking: p.sneaking,
            player_moving: p.player_moving,
            running: p.is_running(),
            sprinting: p.is_sprinting(),
        }
    }
}

impl MenuSession {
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
        }
        *p.moodles.borrow_mut() = Some(live.moodles.clone());
        p.max_weight.set(live.max_weight);
        p.motion
            .set((live.player_moving, live.running, live.sprinting));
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
