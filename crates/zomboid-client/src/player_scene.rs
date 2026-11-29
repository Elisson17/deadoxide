//! Bridge from the engine's animation-derived displacement to the scene's
//! existing IsoMovingObject collision/height resolver. No velocity fallback.
use zomboid_engine::zombie::characters::player_runtime::{LocalPlayer, MovementRateInputs};
use zomboid_engine::zombie::iso::vector2::Vector2;
use zomboid_scene::{
    scene::{Mover, MovingObject, Scene},
    sim::Player,
};

/// The scene keeps the original collision axis alternation and square identity
/// across ticks. LocalPlayer owns the authoritative resolved world position.
pub struct PlayerCollision {
    moving: MovingObject,
}

impl PlayerCollision {
    pub fn new(scene: &Scene, player: &LocalPlayer) -> Result<Self, String> {
        let m = &player.base.moving;
        let square = scene
            .current_square(m.x, m.y, m.z)
            .ok_or("player spawn has no resident square")?;
        Ok(Self {
            moving: MovingObject::new(m.x, m.y, m.z, Some(square)),
        })
    }

    pub fn position(&self) -> Mover {
        Mover {
            x: self.moving.x,
            y: self.moving.y,
            z: self.moving.z,
        }
    }

    pub fn square(&self) -> Option<(i32, i32, i32)> {
        self.moving.current
    }

    /// Resolve terrain from the resident world. Weather, equipment and bump
    /// events are not connected yet: the controlled player is dry and naked.
    pub fn rates(&self, scene: &Scene, player: &LocalPlayer) -> Result<MovementRateInputs, String> {
        let p = &player.base.moving;
        let square = scene
            .current_square(p.x, p.y, p.z)
            .ok_or("player's current square is not resident")?;
        let t = scene
            .player_terrain(square)
            .ok_or("player terrain unavailable")?;
        MovementRateInputs {
            in_room: t.in_room,
            outside: t.outside,
            natural_floor: t.natural_floor,
            sand: t.sand,
            tree_slow_factor: t.tree_slow_factor,
            near_wall_crouching: scene.player_near_wall_sneak_bonus(square)? > 1.0,
            ..Default::default()
        }
        .with_body(&player.body_damage)
    }

    /// zombie.iso.IsoMovingObject.postupdate. Re-resolve membership after an
    /// asynchronous chunk replacement; retain only coordinates, never references
    /// into an unloaded chunk. Caller consumes deferred movement before input.
    pub fn resolve(&mut self, scene: &Scene, delta: Vector2) -> Result<(), String> {
        if !delta.x.is_finite() || !delta.y.is_finite() {
            return Err("non-finite player root motion".into());
        }
        let m = &mut self.moving;
        m.current = Some(
            scene
                .current_square(m.x, m.y, m.z)
                .ok_or("player's current square was unloaded")?,
        );
        m.lx = m.x;
        m.ly = m.y;
        m.nx = m.x + delta.x;
        m.ny = m.y + delta.y;
        scene.postupdate_for(m, true);
        if m.current.is_none() {
            return Err("player collision did not resolve a resident square".into());
        }
        Ok(())
    }

    pub fn sync(&self, player: &mut LocalPlayer) {
        let m = &self.moving;
        player.set_resolved_position(m.x, m.y, m.z, m.current);
    }

    /// The legacy World.player is a read-only mirror for the clock/zombie
    /// harness, not a second player movement authority.
    pub fn mirror(&self) -> Player {
        let m = &self.moving;
        Player {
            x: m.x,
            y: m.y,
            z: m.z.floor() as i32,
        }
    }

    pub fn collided(&self) -> bool {
        self.moving.collided_this_frame
    }
}
