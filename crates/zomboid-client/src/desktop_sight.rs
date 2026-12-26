//! Which zombies and animals the player sees, and how solid each is drawn: `IsoGameCharacter.updateSeenVisibility` and
//! `TestIfSeen`, the target alphas of `IsoPlayer.updateLOS` and `IsoObject.updateAlpha`, over the square lights the scene
//! drew last. Once per drawn frame, as the original's update.
//!
//! NOT PORTED: the head square of a zombie in a window (`canSeeHeadSquare`), an animal on the player's rope (always
//! shown), what the player wears over the ears.
use std::collections::HashMap;
use std::time::Instant;
use zomboid_engine::zombie::characters::player_runtime::LocalPlayer;
use zomboid_engine::zombie::characters::stats::CharacterStat;
use zomboid_scene::cutaway_view::LightMap;

/// IsoGameCharacter.getDetectionRange, with nothing worn over the ears
pub fn detection_range(p: &LocalPlayer) -> f32 {
    let mut range = if p.has_trait("Deaf") { 2.0f32 } else { 3.5 };
    range += if p.has_trait("KeenHearing") { 3.0 } else { 0.0 };
    range -= if p.has_trait("HardOfHearing") {
        1.0
    } else {
        0.0
    };
    range = 2.0 + (range.max(2.0) - 2.0);
    range -= p.stats.get(CharacterStat::Fatigue);
    range - p.stats.get(CharacterStat::Intoxication) * 0.01
}

/// The looking player of this frame.
pub struct Eyes<'a> {
    pub at: [f32; 3],
    /// getLookVector
    pub look: [f32; 2],
    pub detection_range: f32,
    pub asleep: bool,
    /// GameTime.getViewDist
    pub view_dist: f32,
    /// IsoGameCharacter.getAlphaUpdateRateMul's share of the traits
    pub fade_rate: f32,
    pub lights: &'a LightMap,
}

/// A character that may be seen.
pub struct Body {
    pub id: usize,
    pub at: [f32; 3],
    pub in_room: bool,
    /// IsoZombie.isFakeDead: always solid
    pub fake_dead: bool,
}

#[derive(Clone, Copy, Default)]
struct Fade {
    alpha: f32,
    target: f32,
    /// `isVisibleToPlayer`
    visible: bool,
}

#[derive(Default)]
struct Sight {
    fades: HashMap<usize, Fade>,
    last: Option<Instant>,
}

thread_local! {
    /// The window's, which draws and steps the world on one thread
    static SIGHT: std::cell::RefCell<Sight> = Default::default();
}

/// GameTime.getViewDist: ClimateManager.getViewDistance
pub fn view_dist() -> f32 {
    use zomboid_engine::zombie::iso::weather::climate_manager::FLOAT_VIEW_DISTANCE;
    crate::session_ui::world_time().map_or(42.0, |(_, t)| {
        (t.climate.get_climate_float(FLOAT_VIEW_DISTANCE)).get_final_value()
    })
}

/// The frame's bodies; those that are gone are forgotten. Nothing changes while the game is `paused`.
pub fn update(e: &Eyes, bodies: impl Iterator<Item = Body>, paused: bool) {
    SIGHT.with_borrow_mut(|s| s.update(e, bodies, paused));
}

/// Without the ported light everything is seen.
pub fn forget() {
    SIGHT.with_borrow_mut(|s| s.fades.clear());
}

/// `getAlpha(playerIndex)`; 1 for one that was never looked at
pub fn alpha(id: usize) -> f32 {
    SIGHT.with_borrow(|s| s.fades.get(&id).map_or(1.0, |f| f.alpha))
}

fn square([x, y, z]: [f32; 3]) -> (i32, i32, i32) {
    (x.floor() as i32, y.floor() as i32, z.floor() as i32)
}

/// zombie.characters.IsoGameCharacter.TestIfSeen
fn test_if_seen(e: &Eyes, at: [f32; 3]) -> bool {
    let dist = (at[0] - e.at[0]).hypot(at[1] - e.at[1]);
    if dist > e.view_dist {
        return false;
    }
    let Some(light) = e.lights.get(&square(at)) else {
        return false;
    };
    let mut can_see = light.vis & 2 != 0;
    if !can_see && light.vis & 4 != 0 {
        can_see = dist < e.detection_range;
    }
    if !can_see {
        return false;
    }
    let mean = |c: [f32; 3]| (c[0] + c[1] + c[2]) / 3.0;
    let mut delta = mean(light.light_info);
    if dist < e.detection_range {
        if let Some(own) = e.lights.get(&square(e.at)) {
            delta = delta.max(mean(own.light_info));
        }
    }
    if delta > 0.6 {
        delta = 1.0;
    }
    let mut delta2 = 1.0 - dist / e.view_dist;
    if delta == 1.0 && delta2 > 0.3 {
        delta2 = 1.0;
    }
    // getDotWithForwardDirection
    let (dx, dy) = (at[0] - e.at[0], at[1] - e.at[1]);
    let dot = if dist > 0.0 {
        (dx * e.look[0] + dy * e.look[1]) / dist
    } else {
        0.0
    };
    delta = (delta * dot.max(0.5)).max(0.0);
    if dist <= 1.0 {
        delta2 = 1.0;
        delta *= 2.0;
    }
    delta * delta2 * 100.0 > 0.025
}

impl Fade {
    /// One frame of `multiplier` (GameTime.getMultiplier).
    fn update(&mut self, e: &Eyes, b: &Body, multiplier: f32) {
        // IsoPlayer.updateLOS; a character whose square is unknown is passed over
        let dist = (b.at[0] - e.at[0]).hypot(b.at[1] - e.at[1]);
        if let Some(light) = e.lights.get(&square(b.at)) {
            let (can_see, could_see) = (light.vis & 2 != 0, light.vis & 4 != 0);
            if e.asleep || !can_see && (dist >= e.detection_range || !could_see) {
                self.target = 0.0;
            } else if self.visible {
                self.target = 1.0;
            }
            if dist < 2.0 && self.target == 1.0 {
                self.alpha = 1.0;
            }
        }
        // IsoZombie.updateAlpha, IsoObject.updateAlpha
        if b.fake_dead {
            (self.alpha, self.target) = (1.0, 1.0);
        } else {
            let step = multiplier * 0.28;
            let rate = 0.25 * if b.in_room { 2.0 } else { 1.0 } * e.fade_rate;
            if self.alpha < self.target {
                self.alpha = (self.alpha + step * rate).min(self.target);
            } else if self.alpha > self.target {
                self.alpha = (self.alpha - step / 14.0).max(self.target);
            }
        }
        // IsoGameCharacter.updateSeenVisibility
        self.visible = test_if_seen(e, b.at);
        if !self.visible {
            self.target = 0.0;
        }
    }
}

impl Sight {
    fn update(&mut self, e: &Eyes, bodies: impl Iterator<Item = Body>, paused: bool) {
        let now = Instant::now();
        // a first frame shows at once what the original fades in behind its loading screen
        let first = self.last.is_none();
        let seconds = (self.last.replace(now)).map_or(1.0 / 60.0, |t| (now - t).as_secs_f64());
        let multiplier = zomboid_engine::zombie::game_time::GameTime {
            fps_multiplier: ((60.0 * seconds) as f32).min(5.0),
            ..Default::default()
        }
        .get_multiplier();
        let mut kept = HashMap::with_capacity(self.fades.len());
        for b in bodies {
            let mut fade = self.fades.get(&b.id).copied().unwrap_or_default();
            if !paused {
                fade.update(e, &b, multiplier);
            }
            if first {
                fade.visible = b.fake_dead || test_if_seen(e, b.at);
                fade.target = f32::from(u8::from(fade.visible));
                fade.alpha = fade.target;
            }
            kept.insert(b.id, fade);
        }
        self.fades = kept;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zomboid_scene::cutaway_view::SquareLight;

    fn light(vis: u8, info: f32) -> SquareLight {
        SquareLight {
            vis,
            light_info: [info; 3],
            dark_multi: 1.0,
            target_dark_multi: 1.0,
            light_level: 0,
            verts: [0; 8],
            lights_count: 0,
            lights: Default::default(),
        }
    }

    fn eyes(lights: &LightMap) -> Eyes<'_> {
        Eyes {
            at: [0.5, 0.5, 0.0],
            look: [1.0, 0.0],
            detection_range: 3.5,
            asleep: false,
            view_dist: 42.0,
            fade_rate: 1.0,
            lights,
        }
    }

    fn body(x: f32) -> Body {
        Body {
            id: 7,
            at: [x, 0.5, 0.0],
            in_room: false,
            fake_dead: false,
        }
    }

    #[test]
    fn a_seen_zombie_fades_in_and_out_as_updatealpha() {
        let mut lights = LightMap::new();
        lights.insert((0, 0, 0), light(7, 1.0));
        lights.insert((10, 0, 0), light(7, 1.0));
        let b = body(10.5);
        let mut f = Fade::default();
        // seen in the first frame, the target follows in the second: 0.28 * 0.25 a frame of multiplier 1
        f.update(&eyes(&lights), &b, 1.0);
        assert_eq!((f.visible, f.alpha), (true, 0.0));
        f.update(&eyes(&lights), &b, 1.0);
        assert!((f.alpha - 0.07).abs() < 1e-6);
        for _ in 0..20 {
            f.update(&eyes(&lights), &b, 1.0);
        }
        assert_eq!(f.alpha, 1.0);
        // behind the player: could see, does not
        lights.insert((10, 0, 0), light(5, 1.0));
        f.update(&eyes(&lights), &b, 1.0);
        assert!((f.alpha - (1.0 - 0.02)).abs() < 1e-6);
        for _ in 0..60 {
            f.update(&eyes(&lights), &b, 1.0);
        }
        assert_eq!(f.alpha, 0.0);
    }

    #[test]
    fn near_enough_to_be_heard_or_in_the_dark() {
        let mut lights = LightMap::new();
        lights.insert((0, 0, 0), light(7, 1.0));
        lights.insert((-3, 0, 0), light(4, 1.0));
        assert!(test_if_seen(&eyes(&lights), [-2.5, 0.5, 0.0]));
        lights.insert((-5, 0, 0), light(4, 1.0));
        assert!(!test_if_seen(&eyes(&lights), [-4.5, 0.5, 0.0]));
        // no light at all on it, and too far to share the player's
        lights.insert((10, 0, 0), light(7, 0.0));
        assert!(!test_if_seen(&eyes(&lights), [10.5, 0.5, 0.0]));
    }
}
