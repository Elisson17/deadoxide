//! IsoZombie.spottedNew, ordinary local same-level player sight.
//! The caller owns the IsoPlayer visibility scan, square lighting and shelter
//! facts; no hearing, path creation, forced spots or vehicle sight here.
use super::{IsoZombie, ZombieState};
use crate::{
    java::{self, JavaRandom},
    zombie::{
        core::{math::pz_math, random::rand_abstract::RandAbstract},
        iso::vector2::Vector2,
    },
};

#[derive(Clone, Copy, Debug)]
pub struct SpotFacts {
    pub player_position: [f32; 3],
    pub zombie_look: [f32; 2],
    pub player_light_rgb: [f32; 3],
    /// IsoGridSquare.getLightLevel for an existing target (max RGB).
    pub target_light_level: Option<f32>,
    pub daylight: f32,
    pub ambient: f32,
    pub rain: f32,
    pub fog: f32,
    pub view_dist: f32,
    pub view_dist_max: f32,
    pub lore_sight: i32,
    pub worn_vision_modifier: f32,
    pub movement_length: f32,
    pub running: bool,
    pub sneaking: bool,
    pub aiming: bool,
    pub sneak_level: i32,
    pub inconspicuous: bool,
    pub conspicuous: bool,
    pub shelter_modifier: f32,
    /// IsoPlayer.TestZombieSpotPlayer's upstream couldSee (including head square) gate.
    pub vision_blocked: bool,
    pub player_dead: bool,
    pub player_ghost: bool,
    pub zombie_smoke: bool,
    pub player_seen_this_frame: bool,
    pub player_could_be_seen_this_frame: bool,
    pub player_just_moved: bool,
    pub zombie_square_can_see: bool,
    pub zombie_square_could_see: bool,
    pub realworld_seconds: f32,
    pub multiplier: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpotOutcome {
    pub chance: f32,
    pub success: bool,
    pub seen: bool,
    pub could_seen: bool,
    pub sneak_xp: bool,
    pub lightfoot_xp: bool,
    pub targeted: bool,
    pub last_seen: Option<[i32; 3]>,
    pub vision_radius: Option<f32>,
}

/// IsoGameCharacter.getSneakSpotMod (including final 1.2 multiplier).
pub fn sneak_spot_modifier(level: i32) -> f32 {
    let result = match level {
        1 => 0.9,
        2 => 0.8,
        3 => 0.75,
        4 => 0.7,
        5 => 0.65,
        6 => 0.6,
        7 => 0.55,
        8 => 0.5,
        9 => 0.45,
        10 => 0.4,
        _ => 0.95,
    };
    result * 1.2
}

/// IsoZombie.updateVisionRadius/getVisionRadiusAdjusted.
pub fn vision_radius(f: &SpotFacts, sight: i32, has_target: bool) -> f32 {
    let light = if has_target {
        f.target_light_level.unwrap_or_else(|| {
            f.player_light_rgb[0]
                .max(f.player_light_rgb[1])
                .max(f.player_light_rgb[2])
        })
    } else {
        java::math_min_f32(f.daylight, f.ambient)
    };
    let darkness = (1.0 - light) * 5.0;
    let mut result = 20.0 - java::math_max_f32(darkness, f.rain * 2.5 + f.fog * 7.0);
    if sight == 1 || f.lore_sight == 1 {
        result *= 1.75;
    }
    if sight == 3 || f.lore_sight == 3 {
        result *= 0.35;
    }
    result /= f.worn_vision_modifier;
    pz_math::clamp(result, 10.0, 20.0)
}

/// Probability and RNG stages of ordinary spottedNew. The scan calls this
/// for visible squares even when the zombie is looking away; chance zero
/// still consumes the original Next(10000) and eligible sneak-XP rolls.
fn roll_spot<R: JavaRandom>(
    rand: &mut RandAbstract<R>,
    f: SpotFacts,
    zombie_position: [f32; 3],
    sight: i32,
    inactive: bool,
    has_target: bool,
    bonus_spot_time: f32,
) -> SpotOutcome {
    let mut o = SpotOutcome {
        seen: f.player_seen_this_frame,
        could_seen: f.player_could_be_seen_this_frame,
        ..Default::default()
    };
    if f.vision_blocked || f.player_dead || f.player_ghost || f.zombie_smoke {
        return o;
    }
    let zs = zombie_position.map(pz_math::fastfloor);
    let ps = f.player_position.map(pz_math::fastfloor);
    if zs[2] != ps[2] {
        return o;
    }
    let mut delta = Vector2::new(
        f.player_position[0] - zombie_position[0],
        f.player_position[1] - zombie_position[1],
    );
    let dist = delta.get_length();
    if dist > f.view_dist {
        return o;
    }
    let view_dist = (if dist < f.view_dist {
        dist
    } else {
        f.view_dist
    }) * 1.1;
    let view_dist = if view_dist > f.view_dist_max {
        f.view_dist_max
    } else {
        view_dist
    };
    let light = (f.player_light_rgb[0] + f.player_light_rgb[1] + f.player_light_rgb[2]) / 3.0;
    let mut chance = 100.0 * java::math_max_f32(0.0, java::math_min_f32(1.0, light));
    let radius = vision_radius(&f, sight, has_target);
    o.vision_radius = Some(radius);
    if delta.x.abs() + delta.y.abs() > radius {
        chance = 0.0;
    }
    delta.normalize();
    let cos = f.zombie_look[0] * delta.x + f.zombie_look[1] * delta.y;
    if view_dist > 0.5 {
        if cos < -0.4 {
            chance = 0.0;
        } else if cos < -0.2 {
            chance /= 8.0;
        } else if cos < -0.0 {
            chance /= 4.0;
        } else if cos < 0.2 {
            chance /= 2.0;
        } else if cos <= 0.4 {
            chance *= 2.0;
        } else if cos <= 0.6 {
            chance *= 8.0;
        } else if cos <= 0.8 {
            chance *= 16.0;
        } else {
            chance *= 32.0;
        }
    }
    o.targeted = chance > 0.0 && has_target && f.zombie_square_can_see;
    chance *= if f.movement_length == 0.5 {
        1.0
    } else if f.movement_length == 1.0 {
        1.5
    } else if f.movement_length == 1.5 {
        2.0
    } else {
        0.8
    };
    if view_dist < 5.0 && ((!f.running && !f.sneaking && !f.aiming) || f.running) {
        chance *= 3.0;
    }
    if f.sneaking {
        chance *= sneak_spot_modifier(f.sneak_level);
    }
    if bonus_spot_time > 0.0 {
        chance *= 5.0;
    }
    if sight == 1 {
        chance *= 2.5;
    }
    if sight == 3 {
        chance *= 0.45;
    }
    if inactive {
        chance *= 0.25;
    }
    chance *= if f.conspicuous {
        1.2
    } else if f.inconspicuous {
        0.8
    } else {
        1.0
    };
    if f.sneaking && zs != ps {
        chance *= f.shelter_modifier;
    }
    chance /= f.worn_vision_modifier;
    chance = pz_math::fastfloor(chance) as f32;
    chance = java::math_min_f32(chance, 400.0) / 400.0;
    chance = java::math_min_f32(1.0, java::math_max_f32(0.0, chance));
    chance = (1.0 - java::math_pow(f64::from(1.0 - chance), f64::from(f.multiplier))) as f32;
    chance *= 100.0;
    o.chance = chance;
    o.success = (rand.next(10000) as f32 / 100.0) < chance;
    if o.success {
        o.seen = true;
        o.last_seen = Some(ps);
    } else {
        if chance > 20.0 && view_dist < 15.0 {
            o.could_seen = true;
        }
        if !o.could_seen && !o.seen && f.sneaking && f.player_just_moved {
            let bound = (1100.0 * (1.0 / f.multiplier)) as i32;
            o.sneak_xp = rand.next(bound) == 0;
            o.lightfoot_xp = rand.next(bound) == 0;
        }
    }
    o
}

impl IsoZombie {
    /// The ordinary same-level resident's successful sight state. Path and
    /// lunge admission remain the native action/state owner responsibility.
    /// The outcome includes all last-seen coordinates (SpState currently
    /// stores only X) and player flags/XP events for the desktop owner.
    pub fn spot_player<R: JavaRandom>(
        &mut self,
        rand: &mut RandAbstract<R>,
        facts: SpotFacts,
    ) -> Result<SpotOutcome, String> {
        if !facts.multiplier.is_finite()
            || facts.multiplier <= 0.0
            || !facts.worn_vision_modifier.is_finite()
            || facts.worn_vision_modifier <= 0.0
        {
            return Err("invalid spottedNew multiplier or worn vision modifier".into());
        }
        let empty = SpotOutcome {
            seen: facts.player_seen_this_frame,
            could_seen: facts.player_could_be_seen_this_frame,
            ..Default::default()
        };
        if self.is_dead() || self.sp.current.is_none() {
            return Ok(empty);
        }
        if facts.zombie_smoke {
            self.sp.target = false;
            return Ok(empty);
        }
        let m = &self.character.moving;
        let o = roll_spot(
            rand,
            facts,
            [m.x, m.y, m.z],
            self.sight,
            self.inactive,
            self.sp.target,
            self.bonus_spot_time,
        );
        if let Some(last) = o.last_seen {
            self.bonus_spot_time = 720.0;
            self.sp.last_target_seen_x = last[0];
            if self.current_state != Some(ZombieState::StaggerBack) {
                if !self.sp.target {
                    self.sp.target_seen_time = 0.0;
                }
                self.sp.target = true;
                self.sp.vector_to_target = Vector2::new(
                    facts.player_position[0] - m.x,
                    facts.player_position[1] - m.y,
                );
                self.time_since_seen_flesh = 0.0;
                self.sp.target_seen_time += facts.realworld_seconds;
                self.sp.can_see_target = facts.zombie_square_could_see;
            }
        }
        Ok(o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    struct Scripted(VecDeque<(i32, i32)>);
    impl JavaRandom for Scripted {
        fn next_int_bound(&mut self, bound: i32) -> i32 {
            let (expected, value) = self.0.pop_front().expect("unexpected spot draw");
            assert_eq!(bound, expected);
            value
        }
        fn next_float(&mut self) -> f32 {
            panic!("spottedNew uses integer rolls")
        }
    }
    fn facts() -> SpotFacts {
        SpotFacts {
            player_position: [6.0, 0.0, 0.0],
            zombie_look: [1.0, 0.0],
            player_light_rgb: [0.1; 3],
            target_light_level: None,
            daylight: 1.0,
            ambient: 1.0,
            rain: 0.0,
            fog: 0.0,
            view_dist: 20.0,
            view_dist_max: 20.0,
            lore_sight: 2,
            worn_vision_modifier: 1.0,
            movement_length: 0.0,
            running: false,
            sneaking: false,
            aiming: false,
            sneak_level: 0,
            inconspicuous: false,
            conspicuous: false,
            shelter_modifier: 1.0,
            vision_blocked: false,
            player_dead: false,
            player_ghost: false,
            zombie_smoke: false,
            player_seen_this_frame: false,
            player_could_be_seen_this_frame: false,
            player_just_moved: false,
            zombie_square_can_see: true,
            zombie_square_could_see: true,
            realworld_seconds: 1.0 / 30.0,
            multiplier: 1.0,
        }
    }
    fn roll(f: SpotFacts, sight: i32, bonus: f32, draws: &[(i32, i32)]) -> SpotOutcome {
        let mut r = RandAbstract::new(Scripted(draws.iter().copied().collect()));
        let out = roll_spot(&mut r, f, [0.0; 3], sight, false, false, bonus);
        assert!(r.rand.0.is_empty());
        out
    }
    #[test]
    fn no_spot_roll_through_blocked_square_or_other_floor() {
        let f = facts();
        assert_eq!(
            roll(
                SpotFacts {
                    vision_blocked: true,
                    ..f
                },
                2,
                720.0,
                &[]
            )
            .chance,
            0.0
        );
        assert!(
            !roll(
                SpotFacts {
                    player_position: [6.0, 0.0, 1.0],
                    ..f
                },
                2,
                720.0,
                &[]
            )
            .success
        );
        assert!(
            !roll(
                SpotFacts {
                    view_dist: 5.0,
                    ..f
                },
                2,
                720.0,
                &[]
            )
            .success
        );
    }
    #[test]
    fn forward_probability_and_strict_random_threshold() {
        let f = facts();
        let o = roll(f, 2, 0.0, &[(10000, 6399)]);
        assert!((o.chance - 64.0).abs() < 0.00001);
        assert!(o.success && o.seen);
        assert_eq!(o.last_seen, Some([6, 0, 0]));
        let o = roll(f, 2, 0.0, &[(10000, 6400)]);
        assert!(!o.success && o.could_seen);
        assert!(roll(f, 2, 720.0, &[(10000, 9999)]).success);
    }
    #[test]
    fn rear_and_sneak_shelter_preserve_actual_rolls() {
        let f = facts();
        let o = roll(
            SpotFacts {
                zombie_look: [-1.0, 0.0],
                sneaking: true,
                player_just_moved: true,
                ..f
            },
            2,
            0.0,
            &[(10000, 0), (1100, 0), (1100, 1)],
        );
        assert_eq!(o.chance, 0.0);
        assert!(!o.success && o.sneak_xp && !o.lightfoot_xp);
        let o = roll(
            SpotFacts {
                sneaking: true,
                sneak_level: 10,
                shelter_modifier: 0.5,
                ..f
            },
            2,
            0.0,
            &[(10000, 1526)],
        );
        assert!((o.chance - 15.25).abs() < 0.00001);
        assert!(!o.success && !o.could_seen);
    }
    #[test]
    fn climate_radius_and_manhattan_vision_boundary() {
        let f = SpotFacts {
            daylight: 0.2,
            ambient: 0.5,
            rain: 1.0,
            fog: 1.0,
            ..facts()
        };
        assert_eq!(vision_radius(&f, 2, false), 10.5);
        assert_eq!(vision_radius(&f, 1, false), 18.375);
        assert_eq!(vision_radius(&f, 3, false), 10.0);
        let o = roll(
            SpotFacts {
                player_position: [6.0, 6.0, 0.0],
                ..f
            },
            2,
            0.0,
            &[(10000, 0)],
        );
        assert_eq!(o.chance, 0.0);
        assert!(!o.success);
    }
}
