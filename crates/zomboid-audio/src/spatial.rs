//! 2D isometric spatial audio attenuation and stereo panning.
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4};

use zomboid_game::SoundEventSnapshot;

/// Computed stereo mix gains and 3D isometric distance for a sound event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialMix {
    pub gain_left: f32,
    pub gain_right: f32,
    pub distance: f32,
}

/// Tuning parameters for isometric distance attenuation and floor height weighting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialParams {
    /// Distance (in world tiles) within which sound plays at full volume.
    pub min_distance: f32,
    /// Distance (in world tiles) at or beyond which sound is silent.
    pub max_distance: f32,
    /// Rolloff steepness factor for inverse-like distance attenuation.
    pub rolloff: f32,
    /// Vertical distance weight per floor (`z` level) in tile units.
    pub floor_height: f32,
}

impl Default for SpatialParams {
    fn default() -> Self {
        Self {
            min_distance: 1.0,
            max_distance: 32.0,
            rolloff: 2.0,
            floor_height: 3.0,
        }
    }
}

/// Computes `SpatialMix` for `event` relative to `listener` `(px, py, pz)` in Project Zomboid's
/// isometric coordinate space, where screen-right aligns with `(+x, -y)`.
pub fn compute_spatial_mix(
    listener: (f32, f32, i32),
    event: &SoundEventSnapshot,
    params: &SpatialParams,
) -> SpatialMix {
    let dx = event.x - listener.0;
    let dy = event.y - listener.1;
    let dz = (event.z - listener.2) as f32 * params.floor_height;

    let horiz_sq = dx * dx + dy * dy;
    let distance = (horiz_sq + dz * dz).sqrt();

    let volume = event.volume.clamp(0.0, 1.0);
    let min_d = params.min_distance.max(0.0);
    let max_d = params.max_distance.max(min_d + f32::EPSILON);

    let atten = if distance <= min_d {
        1.0
    } else if distance >= max_d {
        0.0
    } else {
        let t = (distance - min_d) / (max_d - min_d);
        (1.0 - t) / (1.0 + params.rolloff.max(0.0) * t)
    };

    // Isometric screen-right unit vector in world (x, y) space is (1/sqrt(2), -1/sqrt(2)).
    let horiz = horiz_sq.sqrt();
    let pan = if horiz <= 1e-4 {
        0.0
    } else {
        let screen_right = (dx - dy) * FRAC_1_SQRT_2;
        let denom = horiz.max(min_d.max(1e-4));
        (screen_right / denom).clamp(-1.0, 1.0)
    };

    // Constant-power pan law: pan = -1 => full left, 0 => equal (-3 dB), +1 => full right.
    let angle = (pan + 1.0) * FRAC_PI_4;
    let total_gain = atten * volume;

    SpatialMix {
        gain_left: total_gain * angle.cos(),
        gain_right: total_gain * angle.sin(),
        distance,
    }
}
