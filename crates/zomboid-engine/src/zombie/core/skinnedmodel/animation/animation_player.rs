//! zombie.core.skinnedmodel.animation.AnimationPlayer, the body-angle part: `setTargetDirection`, `DoAngles`
//! (`interpolateBodyAngle`, `interpolateBodyTwist`, `interpolateShoulderTwist`) and the fields they keep. The bone
//! transforms of the standard animation path are exposed through SkeletonPose. Human twist/reparent
//! stages are opt-in; shared parent-player poses and the ragdoll controller remain unported. The deferred (root) movement the tracks
//! produce is accumulated here (`calculateDeferredMovement`, in `AdvancedAnimator`, fills the fields).
use super::{animation_clips::AnimationClips, animation_track::AnimationTrack, pose::SkeletonPose};
use crate::org::lwjgl::util::vector::matrix4f::Matrix4f;
use crate::zombie::core::math::pz_math;
use crate::zombie::core::skinnedmodel::model::skinning_data::SkinningData;
use crate::zombie::iso::vector2::Vector2;
use std::sync::Arc;

#[path = "pose_adjustments.rs"]
pub mod pose_adjustments;
use pose_adjustments::PoseAdjustments;

const PI: f32 = std::f64::consts::PI as f32;

/// zombie.iso.Vector2.getDirection(x, y): `PZMath.wrap((float) Math.atan2(y, x), -PI, PI)`.
pub fn vector2_get_direction(x: f32, y: f32) -> f32 {
    let angle = crate::java_fdlibm::atan2(f64::from(y), f64::from(x)) as f32;
    pz_math::wrap(angle, -PI, PI)
}

/// AnimationPlayer angle and optional standard visual pose state (field initialisers: `maxTwistAngle = degToRad(70)`,
/// `shoulderTwistWeight = 1`, `angleStepDelta = angleTwistDelta = 1`).
#[derive(Clone, Debug)]
pub struct AnimationPlayer {
    pub angle: f32,
    pub target_angle: f32,
    pub twist_angle: f32,
    pub shoulder_twist_angle: f32,
    pub shoulder_twist_weight: f32,
    pub target_twist_angle: f32,
    pub max_twist_angle: f32,
    pub excess_twist: f32,
    pub angle_step_delta: f32,
    pub angle_twist_delta: f32,
    target_dir: Vector2,
    /// `deferredRotationWeight` and `deferredAngleDelta` of the last `calculateDeferredMovement`
    pub deferred_rotation_weight: f32,
    pub deferred_angle_delta: f32,
    /// `deferredMovementAccum`: the movement not yet taken by `getDeferredMovement(result, true)`
    pub deferred_movement_accum: Vector2,
    /// `deferredMovement`: the accumulated movement as of the last calculation
    pub deferred_movement: Vector2,
    pub character_allows_twist: bool,
    standard_pose: Option<StandardPoseState>,
    counter_rotation_bone: Option<String>,
    pose_adjustments: Option<PoseAdjustments>,
}

/// Java initSkinningData resets boneTransformsNeedFirstFrame on a change of skeleton
/// identity (not merely bone count). Keep an owned immutable handle to make this test safe.
#[derive(Clone, Debug)]
struct StandardPoseState {
    skinning: Arc<SkinningData>,
    pose: SkeletonPose,
    need_first_frame: bool,
}

impl Default for AnimationPlayer {
    fn default() -> Self {
        AnimationPlayer {
            angle: 0.0,
            target_angle: 0.0,
            twist_angle: 0.0,
            shoulder_twist_angle: 0.0,
            shoulder_twist_weight: 1.0,
            target_twist_angle: 0.0,
            max_twist_angle: pz_math::deg_to_rad(70.0),
            excess_twist: 0.0,
            angle_step_delta: 1.0,
            angle_twist_delta: 1.0,
            target_dir: Vector2::default(),
            deferred_rotation_weight: 0.0,
            deferred_angle_delta: 0.0,
            deferred_movement_accum: Vector2::default(),
            deferred_movement: Vector2::default(),
            character_allows_twist: false,
            standard_pose: None,
            counter_rotation_bone: None,
            pose_adjustments: None,
        }
    }
}

impl AnimationPlayer {
    /// Visual part of Java updateAnimation_StandardAnimation, limited to
    /// updateMultiTrackBoneTransforms -> updateModelTransforms. Tracks must already have
    /// advanced via AnimationTrack.update_keyframes / AdvancedAnimator.update_animation_player,
    /// including their deferred counters, and their clips must have been imported against
    /// this same skeleton. This does not advance time, dispatch events or mutate
    /// the angle/root-motion state. If player adjustments are enabled, call after
    /// DoAngles and deferred movement calculation so twist sees the updated angle.
    ///
    /// On success the resulting pose is retained for subsequent partial-weight blends.
    /// A new skeleton identity starts fresh even if it has the same number of bones.
    /// Its track list must be replaced by the caller, as it is owned by AdvancedAnimator.
    /// An error (including unsupported tracks) leaves the last successful pose intact.
    pub fn update_standard_pose(
        &mut self,
        skinning: &Arc<SkinningData>,
        tracks: &[AnimationTrack],
        interpolate: bool,
    ) -> Result<&SkeletonPose, String> {
        let previous = self
            .standard_pose
            .as_ref()
            .filter(|s| Arc::ptr_eq(&s.skinning, skinning));
        let previous_pose = previous.filter(|s| !s.need_first_frame).map(|s| &s.pose);
        let counter = self
            .counter_rotation_bone
            .as_ref()
            .and_then(|name| skinning.bone_indices.get(name))
            .map(|&i| i as usize);
        let pose = if let Some(adjustments) = &self.pose_adjustments {
            pose_adjustments::sample_adjusted_pose(
                skinning,
                tracks,
                previous_pose,
                interpolate,
                counter,
                adjustments,
                self.character_allows_twist,
                self.shoulder_twist_angle,
                self.shoulder_twist_weight,
            )?
        } else {
            SkeletonPose::sample_bound_pose(skinning, tracks, previous_pose, interpolate, counter)?
        };
        // LiveAnimationTrackEntries includes weights equal to .001; the Java player only
        // clears boneTransformsNeedFirstFrame when at least one live entry exists.
        let has_live_entry = tracks.iter().any(|t| {
            t.get_blend_weight() >= 0.001
                && (0..16).contains(&t.layer_depth)
                && (t.layer_depth == 0 || !t.is_finished())
        });
        let need_first_frame = previous_pose.is_none() && !has_live_entry;
        self.standard_pose = Some(StandardPoseState {
            skinning: Arc::clone(skinning),
            pose,
            need_first_frame,
        });
        Ok(&self.standard_pose.as_ref().expect("just set").pose)
    }

    /// Use the Human (or other) mesh's exact imported skeleton from the existing clip loader.
    pub fn update_standard_pose_from_clips(
        &mut self,
        clips: &AnimationClips,
        tracks: &[AnimationTrack],
        interpolate: bool,
    ) -> Result<&SkeletonPose, String> {
        let skinning = clips
            .shared_skinning_data()
            .ok_or("AnimationPlayer: visual pose requires AnimationClips::with_keyframes")?;
        self.update_standard_pose(&skinning, tracks, interpolate)
    }

    /// zombie.core.skinnedmodel.animation.AnimationPlayer.setCounterRotationBone.
    /// For human characters IsoGameCharacter.onAnimPlayerCreated binds Bip01.
    pub fn set_counter_rotation_bone(&mut self, name: &str) {
        self.counter_rotation_bone = Some(name.to_owned());
    }

    /// IsoGameCharacter.onAnimPlayerCreated and IsoPlayer.onAnimPlayerCreated:
    /// register the original Human bindings, opt in to the standard visual stages.
    pub fn enable_player_pose_adjustments(&mut self) {
        self.pose_adjustments = Some(PoseAdjustments::player());
        self.set_counter_rotation_bone("Bip01");
    }

    /// AnimationPlayer.setTwistBones, also permits synthetic test skeletons.
    pub fn set_twist_bones(&mut self, names: &[&str]) {
        let settings = self
            .pose_adjustments
            .get_or_insert_with(PoseAdjustments::default);
        if settings.twist_bones.len() != names.len()
            || !settings
                .twist_bones
                .iter()
                .zip(names)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
        {
            settings.twist_bones = names.iter().map(|name| (*name).to_owned()).collect();
        }
    }

    /// AnimationPlayer.addBoneReparent; preserve the original registration order.
    pub fn add_bone_reparent(&mut self, bone: &str, new_parent: &str) {
        let settings = self
            .pose_adjustments
            .get_or_insert_with(PoseAdjustments::default);
        if !settings
            .reparent_bones
            .iter()
            .any(|(a, b)| a.eq_ignore_ascii_case(bone) && b.eq_ignore_ascii_case(new_parent))
        {
            settings
                .reparent_bones
                .push((bone.to_owned(), new_parent.to_owned()));
        }
    }

    /// The controller supplies IsoGameCharacter.isAiming for the final twist step.
    /// Does not itself opt in to the adjusted pose path.
    pub fn set_pose_aiming(&mut self, aiming: bool) {
        if let Some(settings) = &mut self.pose_adjustments {
            settings.aiming = aiming;
        }
    }

    /// Java boneTransformsNeedFirstFrame before updating this tick's pose and deferred weights.
    pub fn standard_pose_needs_first_frame(&self, skinning: &SkinningData) -> bool {
        self.standard_pose
            .as_ref()
            .is_none_or(|s| !std::ptr::eq(s.skinning.as_ref(), skinning) || s.need_first_frame)
    }

    /// The last successfully evaluated standard pose, in animation-mesh bone order.
    pub fn standard_pose(&self) -> Option<&SkeletonPose> {
        self.standard_pose.as_ref().map(|s| &s.pose)
    }

    pub fn standard_skinning(&self) -> Option<&SkinningData> {
        self.standard_pose.as_ref().map(|s| s.skinning.as_ref())
    }

    /// Java getSkinTransforms(skinnedTo): map the current animation skeleton into the
    /// supplied body/clothing mesh palette. A missing pose is an explicit error.
    pub fn standard_skin_transforms(&self, target: &SkinningData) -> Result<Vec<Matrix4f>, String> {
        let state = self
            .standard_pose
            .as_ref()
            .ok_or("AnimationPlayer: no standard pose evaluated")?;
        state.pose.skin_transforms(&state.skinning, target)
    }

    /// Discard visual history when resetting/replacing the animator's tracks. The next
    /// evaluation uses Java's first-frame normalization, not a blend with stale bones.
    /// Angle and deferred movement state are not affected.
    pub fn reset_standard_pose(&mut self) {
        self.standard_pose = None;
    }

    /// AnimationPlayer.updateForwardDirection(character): `setTargetDirection(forward)`, `characterAllowsTwist` and
    /// `shoulderTwistWeight` of the character.
    pub fn update_forward_direction(
        &mut self,
        forward: Vector2,
        allows_twist: bool,
        shoulder_twist_weight: f32,
    ) {
        self.set_target_direction(forward.x, forward.y);
        self.character_allows_twist = allows_twist;
        self.shoulder_twist_weight = shoulder_twist_weight;
    }

    /// AnimationPlayer.setTargetDirection
    pub fn set_target_direction(&mut self, dir_x: f32, dir_y: f32) {
        if self.target_dir.x != dir_x || self.target_dir.y != dir_y {
            self.target_angle = vector2_get_direction(dir_x, dir_y);
            self.target_twist_angle = pz_math::get_closest_angle(self.angle, self.target_angle);
            let target_twist_clamped = pz_math::clamp(
                self.target_twist_angle,
                -self.max_twist_angle,
                self.max_twist_angle,
            );
            self.excess_twist =
                pz_math::get_closest_angle(target_twist_clamped, self.target_twist_angle);
            self.target_dir = Vector2::new(dir_x, dir_y);
        }
    }

    /// AnimationPlayer.getRenderedAngle: `angle + (float) (Math.PI / 2)`.
    pub fn get_rendered_angle(&self) -> f32 {
        self.angle + (std::f64::consts::PI / 2.0) as f32
    }

    /// AnimationPlayer.getDeferredMovement(result, reset): the movement of the last calculation; `reset` clears the
    /// accumulation (not `deferredMovement`).
    pub fn get_deferred_movement(&mut self, reset: bool) -> Vector2 {
        let result = self.deferred_movement;
        if reset {
            self.deferred_movement_accum.set(0.0, 0.0);
        }
        result
    }

    /// AnimationPlayer.applyRotationToDeferredMovement(result, angle): the movement turned to the body's angle and
    /// negated.
    pub fn apply_rotation_to_deferred_movement(result: &mut Vector2, angle: f32) {
        let len = result.normalize();
        result.rotate(angle);
        result.set_length(-len);
    }

    /// AnimationPlayer.setAngleToTarget
    fn set_angle_to_target(&mut self) {
        self.angle = self.target_angle;
    }

    /// AnimationPlayer.DoAngles(deltaT) for a player that is not ragdolling: `GameTime.getMultiplierFromTimeDelta` is
    /// `timeDelta * 0.8F * multiplierBias * 60.0F` (bias 1).
    pub fn do_angles(&mut self, delta_t: f32) {
        let mut angle_scaled_step_base = 0.15f32 * (delta_t * 0.8f32 * 1.0f32 * 60.0f32);
        angle_scaled_step_base = pz_math::min(angle_scaled_step_base, PI);
        self.interpolate_body_angle(angle_scaled_step_base);
        self.interpolate_body_twist(angle_scaled_step_base);
        self.interpolate_shoulder_twist(angle_scaled_step_base);
    }

    fn interpolate_body_angle(&mut self, angle_scaled_step_base: f32) {
        let target_angle = self.target_angle;
        let diff = pz_math::get_closest_angle(self.angle, target_angle);
        if pz_math::equal(diff, 0.0, 0.001) {
            self.set_angle_to_target();
            self.target_twist_angle = 0.0;
        } else {
            let diff_sign = pz_math::sign(diff);
            let angle_step_undeferred =
                angle_scaled_step_base * diff_sign as f32 * self.angle_step_delta;
            let angle_step = if self.deferred_rotation_weight > 0.0 {
                self.deferred_angle_delta * self.deferred_rotation_weight
                    + angle_step_undeferred * (1.0 - self.deferred_rotation_weight)
            } else {
                angle_step_undeferred
            };
            let step_sign = pz_math::sign(angle_step);
            let prev_angle = self.angle;
            let next_angle_unclamped = prev_angle + angle_step;
            let new_diff_unclamped = pz_math::get_closest_angle(next_angle_unclamped, target_angle);
            let new_diff_unclamped_sign = pz_math::sign(new_diff_unclamped);
            if new_diff_unclamped_sign != diff_sign && step_sign == diff_sign {
                self.set_angle_to_target();
                self.target_twist_angle = 0.0;
            } else {
                self.angle = next_angle_unclamped;
                self.target_twist_angle = new_diff_unclamped;
            }
        }
    }

    fn interpolate_body_twist(&mut self, angle_scaled_step_base: f32) {
        let target_twist_unclamped = pz_math::wrap(self.target_twist_angle, -PI, PI);
        let target_twist = pz_math::clamp(
            target_twist_unclamped,
            -self.max_twist_angle,
            self.max_twist_angle,
        );
        self.excess_twist = pz_math::get_closest_angle(target_twist, target_twist_unclamped);
        let twist_diff = pz_math::get_closest_angle(self.twist_angle, target_twist);
        if pz_math::equal(twist_diff, 0.0, 0.001) {
            self.twist_angle = target_twist;
        } else {
            let twist_diff_sign = pz_math::sign(twist_diff);
            let twist_angle_step =
                angle_scaled_step_base * twist_diff_sign as f32 * pz_abs(self.angle_twist_delta);
            let prev_twist = self.twist_angle;
            let next_twist_unclamped = prev_twist + twist_angle_step;
            let new_diff_unclamped = pz_math::get_closest_angle(next_twist_unclamped, target_twist);
            let new_diff_unclamped_sign = pz_math::sign(new_diff_unclamped);
            if new_diff_unclamped_sign == twist_diff_sign {
                self.twist_angle = next_twist_unclamped;
            } else {
                self.twist_angle = target_twist;
            }
        }
    }

    fn interpolate_shoulder_twist(&mut self, angle_scaled_step_base: f32) {
        let target_twist = pz_math::wrap(self.twist_angle, -PI, PI);
        let twist_diff = pz_math::get_closest_angle(self.shoulder_twist_angle, target_twist);
        if pz_math::equal(twist_diff, 0.0, 0.001) {
            self.shoulder_twist_angle = target_twist;
        } else {
            let twist_diff_sign = pz_math::sign(twist_diff);
            let twist_angle_step = angle_scaled_step_base
                * twist_diff_sign as f32
                * pz_abs(self.angle_twist_delta)
                * 0.55f32;
            let prev_twist = self.shoulder_twist_angle;
            let next_twist_unclamped = prev_twist + twist_angle_step;
            let new_diff_unclamped = pz_math::get_closest_angle(next_twist_unclamped, target_twist);
            let new_diff_unclamped_sign = pz_math::sign(new_diff_unclamped);
            if new_diff_unclamped_sign == twist_diff_sign {
                self.shoulder_twist_angle = next_twist_unclamped;
            } else {
                self.shoulder_twist_angle = target_twist;
            }
        }
    }

    /// AnimationPlayer.getLookAngle's body part: `getAngle() + getTwistAngle()`.
    pub fn look_angle(&self) -> f32 {
        self.angle + self.twist_angle
    }
}

/// zombie.core.math.PZMath.abs (float): `val * sign(val)`.
fn pz_abs(val: f32) -> f32 {
    val * pz_math::sign(val) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::java::JavaHashMap;
    use crate::org::lwjgl::util::vector::{quaternion::Quaternion, vector3f::Vector3f};
    use crate::zombie::core::skinnedmodel::animation::{
        animation_clip::AnimationClip, keyframe::Keyframe,
    };
    use std::rc::Rc;

    fn skeleton(name: &str) -> Arc<SkinningData> {
        let mut names = JavaHashMap::default();
        names.put(name.to_string(), 0);
        Arc::new(
            SkinningData::new(
                JavaHashMap::default(),
                vec![Matrix4f::new()],
                vec![Matrix4f::new()],
                &[Matrix4f::new()],
                vec![-1],
                names,
            )
            .unwrap(),
        )
    }

    fn track(x: f32, weight: f32) -> AnimationTrack {
        let mut key = Keyframe::with(
            &Vector3f::of(x, 0.0, 0.0),
            &Quaternion::new(),
            &Vector3f::of(1.0, 1.0, 1.0),
        );
        key.time = 0.0;
        let mut t = AnimationTrack::alloc(0);
        t.start_clip(
            Rc::new(AnimationClip::new(1.0, &[key], "test", true)),
            true,
            5.0,
        );
        t.set_blend_weight(weight);
        t
    }

    fn x(player: &AnimationPlayer) -> f32 {
        player.standard_pose().unwrap().local_prs[0].position.x
    }

    #[test]
    fn visual_pose_keeps_first_frame_normalization_until_active_track() {
        let skinning = skeleton("root");
        let mut player = AnimationPlayer::default();
        assert!(player.standard_pose().is_none());
        assert!(player.standard_skin_transforms(&skinning).is_err());
        player.update_standard_pose(&skinning, &[], true).unwrap();
        assert_eq!(x(&player), 0.0);
        player
            .update_standard_pose(&skinning, &[track(8.0, 0.25)], true)
            .unwrap();
        assert_eq!(x(&player), 8.0);
        player
            .update_standard_pose(&Arc::clone(&skinning), &[track(0.0, 0.25)], true)
            .unwrap();
        assert_eq!(x(&player), 6.0);
        player.update_standard_pose(&skinning, &[], true).unwrap();
        assert_eq!(x(&player), 6.0);
        let palette = player.standard_skin_transforms(&skinning).unwrap();
        assert_eq!(palette[0].m03, 6.0);
    }

    #[test]
    fn new_skeleton_and_reset_start_fresh_without_mutating_motion() {
        let a = skeleton("a");
        let b = skeleton("b");
        let mut player = AnimationPlayer::default();
        player.angle = 2.0;
        player.deferred_movement = Vector2::new(1.0, 3.0);
        player
            .update_standard_pose(&a, &[track(8.0, 1.0)], true)
            .unwrap();
        player
            .update_standard_pose(&b, &[track(4.0, 0.25)], true)
            .unwrap();
        assert_eq!(x(&player), 4.0);
        assert_eq!(
            player.standard_skinning().unwrap().bone_indices.get("b"),
            Some(&0)
        );
        player.reset_standard_pose();
        assert!(player.standard_pose().is_none());
        assert!(player.standard_skinning().is_none());
        player
            .update_standard_pose(&b, &[track(2.0, 0.25)], true)
            .unwrap();
        assert_eq!(x(&player), 2.0);
        assert_eq!(player.angle, 2.0);
        assert_eq!(player.deferred_movement.x, 1.0);
        assert_eq!(player.deferred_movement.y, 3.0);
    }

    #[test]
    fn invalid_pose_inputs_do_not_replace_last_valid_pose() {
        let a = skeleton("a");
        let b = skeleton("b");
        let mut player = AnimationPlayer::default();
        player
            .update_standard_pose(&a, &[track(8.0, 1.0)], true)
            .unwrap();
        let mut unsupported = track(0.0, 1.0);
        unsupported.bone_mask_unported = true;
        assert!(player
            .update_standard_pose(&b, &[unsupported], true)
            .is_err());
        assert!(player
            .update_standard_pose_from_clips(&AnimationClips::default(), &[], true)
            .is_err());
        assert_eq!(x(&player), 8.0);
        assert_eq!(
            player.standard_skinning().unwrap().bone_indices.get("a"),
            Some(&0)
        );
    }
}
