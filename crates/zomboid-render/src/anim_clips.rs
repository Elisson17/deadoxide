//! Real Project Zomboid skeletal animation clip loader (`media/anims_X/Bob/*.x`) via
//! `zomboid_engine::native::assimp::import_file`.
use anyhow::{anyhow, Context, Result};
use std::collections::HashMap;
use std::path::Path;
use zomboid_engine::native::assimp;

/// Sampled keyframe for a single bone channel at time `time`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoneKeyframe {
    pub time: f32,
    pub translation: [f32; 3],
    pub rotation_xyzw: [f32; 4],
}

/// Extracted bone channels from a single `.x` / `.fbx` animation clip.
#[derive(Clone, Debug)]
pub struct LoadedAnimClip {
    pub name: String,
    pub duration: f32,
    pub ticks_per_second: f32,
    pub channels: HashMap<String, Vec<BoneKeyframe>>,
}

impl LoadedAnimClip {
    /// Sample a bone's interpolated translation and quaternion at `time_secs` (looping).
    pub fn sample_bone(&self, bone_name: &str, time_secs: f32) -> Option<BoneKeyframe> {
        let keys = self.channels.get(bone_name)?;
        if keys.is_empty() {
            return None;
        }
        if keys.len() == 1 || self.duration <= 1.0e-5 {
            return Some(keys[0]);
        }
        let tps = if self.ticks_per_second > 0.0 {
            self.ticks_per_second
        } else {
            30.0
        };
        let t = (time_secs * tps).rem_euclid(self.duration);
        let idx = keys.partition_point(|k| k.time <= t);
        let i0 = idx.saturating_sub(1).min(keys.len() - 1);
        let i1 = (i0 + 1).min(keys.len() - 1);
        if i0 == i1 {
            return Some(keys[i0]);
        }
        let a = keys[i0];
        let b = keys[i1];
        let span = (b.time - a.time).max(1.0e-5);
        let alpha = ((t - a.time) / span).clamp(0.0, 1.0);
        let tr = [
            a.translation[0] + (b.translation[0] - a.translation[0]) * alpha,
            a.translation[1] + (b.translation[1] - a.translation[1]) * alpha,
            a.translation[2] + (b.translation[2] - a.translation[2]) * alpha,
        ];
        // Normalized linear interpolation (NLERP) for unit quaternions.
        let mut bx = b.rotation_xyzw;
        let dot = a.rotation_xyzw[0] * bx[0]
            + a.rotation_xyzw[1] * bx[1]
            + a.rotation_xyzw[2] * bx[2]
            + a.rotation_xyzw[3] * bx[3];
        if dot < 0.0 {
            for c in &mut bx {
                *c = -*c;
            }
        }
        let mut q = [
            a.rotation_xyzw[0] + (bx[0] - a.rotation_xyzw[0]) * alpha,
            a.rotation_xyzw[1] + (bx[1] - a.rotation_xyzw[1]) * alpha,
            a.rotation_xyzw[2] + (bx[2] - a.rotation_xyzw[2]) * alpha,
            a.rotation_xyzw[3] + (bx[3] - a.rotation_xyzw[3]) * alpha,
        ];
        let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        if len > 1.0e-6 {
            for c in &mut q {
                *c /= len;
            }
        }
        Some(BoneKeyframe {
            time: t,
            translation: tr,
            rotation_xyzw: q,
        })
    }
}

/// Collection of real Project Zomboid skeletal animation clips loaded from `media/anims_X/Bob/`.
#[derive(Clone, Debug, Default)]
pub struct LoadedAnimSet {
    pub clips: HashMap<String, LoadedAnimClip>,
}

impl LoadedAnimSet {
    /// Load a core set of real Project Zomboid `.x` animation clips from `<game_root>/media/anims_X/Bob/`.
    pub fn load_from_game_root(game_root: &Path) -> Self {
        let dir = game_root.join("media/anims_X/Bob");
        let candidates = [
            ("idle_bat", "Bob_AimToIdle_Bat.X"),
            ("idle_1h", "Bob_AimToIdle_1Hand.X"),
            ("attack_hit", "Bob_Attack1Hand01_Hit.X"),
            ("attack_crit", "Bob_Attack1Hand01_CritHit.X"),
            ("attack_miss", "Bob_Attack1Hand01_Miss.X"),
        ];
        let mut clips = HashMap::new();
        for (key, filename) in candidates {
            let path = dir.join(filename);
            if path.is_file() {
                if let Ok(clip) = load_x_anim_clip(&path) {
                    clips.insert(key.to_string(), clip);
                }
            }
        }
        Self { clips }
    }
}

/// Load a single Project Zomboid `.x` skeletal animation clip via `zomboid_engine::native::assimp`.
pub fn load_x_anim_clip(path: &Path) -> Result<LoadedAnimClip> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("failed to read anim clip {}", path.display()))?;
    let path_str = path.to_string_lossy();
    let scene = assimp::import_file(&path_str, &bytes, "anim")
        .map_err(|e| anyhow!("assimp anim import failed for {}: {e}", path.display()))?;
    let anim = scene
        .animations
        .first()
        .ok_or_else(|| anyhow!("no animations found in {}", path.display()))?;
    let mut channels = HashMap::new();
    for ch in &anim.channels {
        let mut keys = Vec::new();
        let n = ch.rotation_keys.len().max(ch.position_keys.len());
        for i in 0..n {
            let (time, rot) = ch
                .rotation_keys
                .get(i)
                .or_else(|| ch.rotation_keys.last())
                .map(|k| (k.time as f32, [k.value.x, k.value.y, k.value.z, k.value.w]))
                .unwrap_or((0.0, [0.0, 0.0, 0.0, 1.0]));
            let (ptime, tr) = ch
                .position_keys
                .get(i)
                .or_else(|| ch.position_keys.last())
                .map(|k| (k.time as f32, [k.value.x, k.value.y, k.value.z]))
                .unwrap_or((time, [0.0, 0.0, 0.0]));
            keys.push(BoneKeyframe {
                time: if ch.rotation_keys.is_empty() {
                    ptime
                } else {
                    time
                },
                translation: tr,
                rotation_xyzw: rot,
            });
        }
        if !keys.is_empty() {
            channels.insert(ch.node_name.clone(), keys);
        }
    }
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "clip.x".into());
    Ok(LoadedAnimClip {
        name,
        duration: anim.duration as f32,
        ticks_per_second: anim.ticks_per_second as f32,
        channels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_real_pz_anim_clips_when_present() {
        let root = Path::new("/Users/lakomoor/ported/ProjectZomboid");
        if !root.join("media/anims_X/Bob").is_dir() {
            return;
        }
        let set = LoadedAnimSet::load_from_game_root(root);
        assert!(
            !set.clips.is_empty(),
            "expected at least one real Bob_*.X clip to load"
        );
        let clip = set.clips.values().next().unwrap();
        assert!(!clip.channels.is_empty());
        let first_bone = clip.channels.keys().next().unwrap();
        let sample = clip.sample_bone(first_bone, 0.25);
        assert!(sample.is_some());
    }
}
