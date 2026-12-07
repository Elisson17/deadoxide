//! Directional + ambient lighting uniforms and climate-driven shading helpers for the 3D pass.
use zomboid_game::{ClimateSnapshot, GameSnapshot};

/// GPU uniform buffer shared by the 3D character/zombie render pass (`shader_3d.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SceneUniform {
    /// Camera center in isometric world pixels (matches `zomboid-client`'s `CamU.center`).
    pub cam_center: [f32; 2],
    /// Camera scale `[2 * zoom / width, 2 * zoom / height]` (matches `CamU.scale`).
    pub cam_scale: [f32; 2],
    /// `xyz` = normalized directional light vector in world space, `w` = `ambient_light` (0..1).
    pub light_dir: [f32; 4],
    /// `rgb` = directional key-light color, `w` = `fog_intensity`.
    pub light_color: [f32; 4],
    /// `rgb` = ambient/sky fill color, `w` = `rain_intensity`.
    pub ambient_color: [f32; 4],
}

impl SceneUniform {
    /// Build GPU lighting and camera uniforms from camera parameters and a `GameSnapshot`.
    pub fn from_snapshot(cam_center: [f32; 2], cam_scale: [f32; 2], snap: &GameSnapshot) -> Self {
        let params = lighting_from_climate(&snap.climate, snap.time.time_of_day);
        Self {
            cam_center,
            cam_scale,
            light_dir: [
                params.direction[0],
                params.direction[1],
                params.direction[2],
                params.ambient_light,
            ],
            light_color: [
                params.key_color[0],
                params.key_color[1],
                params.key_color[2],
                snap.climate.fog_intensity.clamp(0.0, 1.0),
            ],
            ambient_color: [
                params.ambient_color[0],
                params.ambient_color[1],
                params.ambient_color[2],
                snap.climate.rain_intensity.clamp(0.0, 1.0),
            ],
        }
    }
}

/// CPU-side lighting parameters derived from `ClimateSnapshot` and `time_of_day`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightingParams {
    /// Normalized directional light vector pointing toward the light source.
    pub direction: [f32; 3],
    /// Clamped ambient light multiplier from `ClimateSnapshot::ambient_light`.
    pub ambient_light: f32,
    /// Directional sun/moon RGB tint.
    pub key_color: [f32; 3],
    /// Ambient hemisphere fill RGB tint.
    pub ambient_color: [f32; 3],
}

/// Compute directional light vector and tints from climate and time of day (hours in `0.0..24.0`).
pub fn lighting_from_climate(climate: &ClimateSnapshot, time_of_day: f32) -> LightingParams {
    let hour = time_of_day.rem_euclid(24.0);
    // Sun arcs across the sky from 06:00 to 18:00; moon takes over at night.
    let is_day = (6.0..18.0).contains(&hour);
    let arc = if is_day {
        (hour - 6.0) / 12.0 * std::f32::consts::PI
    } else {
        let night_h = if hour >= 18.0 {
            hour - 18.0
        } else {
            hour + 6.0
        };
        night_h / 12.0 * std::f32::consts::PI
    };

    // Keep the light aligned with the isometric camera's front-upper hemisphere so faces stay sculpted.
    let raw_dir = [
        0.55 + 0.35 * arc.cos(),
        0.45 + 0.25 * arc.sin(),
        0.55 + 0.45 * arc.sin(),
    ];
    let direction = normalize3(raw_dir);

    let ambient_light = climate.ambient_light.clamp(0.12, 1.0);
    let overcast = (climate.rain_intensity * 0.5 + climate.fog_intensity * 0.5).clamp(0.0, 1.0);

    // Warm sun during day, cool moonlight at night; desaturated under rain/fog.
    let (base_key, base_amb) = if is_day {
        ([1.0, 0.96, 0.88], [0.78, 0.84, 0.94])
    } else {
        ([0.62, 0.72, 0.92], [0.50, 0.58, 0.76])
    };

    let key_color = lerp3(base_key, [0.82, 0.84, 0.86], overcast * 0.45);
    let ambient_color = lerp3(base_amb, [0.76, 0.79, 0.82], overcast * 0.5);

    LightingParams {
        direction,
        ambient_light,
        key_color,
        ambient_color,
    }
}

/// CPU reference implementation of the `shader_3d.wgsl` directional + ambient + hit-flash shading.
pub fn shade_color(
    normal: [f32; 3],
    base_color: [f32; 4],
    params: &LightingParams,
    hit_flash: f32,
) -> [f32; 4] {
    let n = normalize3(normal);
    let l = normalize3(params.direction);
    let ndotl = (n[0] * l[0] + n[1] * l[1] + n[2] * l[2]).max(0.0);
    let hemi = (0.5 + 0.5 * n[2]).clamp(0.0, 1.0);
    let amb = params.ambient_light;
    let amb_factor = (0.38 + 0.22 * hemi) * amb;
    let diff_factor = 0.65 * ndotl * amb;

    let mut rgb = [0.0f32; 3];
    for i in 0..3 {
        let lit = base_color[i]
            * (params.ambient_color[i] * amb_factor + params.key_color[i] * diff_factor);
        let flash_target = [1.0, 0.25, 0.2][i];
        let t = hit_flash.clamp(0.0, 1.0);
        rgb[i] = (lit * (1.0 - t) + flash_target * t).clamp(0.0, 1.0);
    }
    [rgb[0], rgb[1], rgb[2], base_color[3]]
}

#[inline]
pub(crate) fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1.0e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_layout_is_64_bytes() {
        assert_eq!(std::mem::size_of::<SceneUniform>(), 64);
    }

    #[test]
    fn ambient_light_modulates_brightness() {
        let bright = ClimateSnapshot {
            ambient_light: 1.0,
            temperature_c: 20.0,
            rain_intensity: 0.0,
            fog_intensity: 0.0,
            wind_intensity: 0.0,
        };
        let dark = ClimateSnapshot {
            ambient_light: 0.2,
            ..bright.clone()
        };
        let p_bright = lighting_from_climate(&bright, 12.0);
        let p_dark = lighting_from_climate(&dark, 12.0);
        let c_bright = shade_color([0.0, 0.0, 1.0], [0.8, 0.6, 0.4, 1.0], &p_bright, 0.0);
        let c_dark = shade_color([0.0, 0.0, 1.0], [0.8, 0.6, 0.4, 1.0], &p_dark, 0.0);
        assert!(c_bright[0] > c_dark[0] * 3.0);
    }

    #[test]
    fn hit_flash_shifts_toward_red() {
        let climate = ClimateSnapshot {
            ambient_light: 0.8,
            temperature_c: 18.0,
            rain_intensity: 0.0,
            fog_intensity: 0.0,
            wind_intensity: 0.0,
        };
        let p = lighting_from_climate(&climate, 12.0);
        let normal = shade_color([0.0, 0.0, 1.0], [0.2, 0.6, 0.2, 1.0], &p, 0.0);
        let flashed = shade_color([0.0, 0.0, 1.0], [0.2, 0.6, 0.2, 1.0], &p, 0.8);
        assert!(flashed[0] > normal[0] + 0.5);
    }
}
