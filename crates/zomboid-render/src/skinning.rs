//! Skeletal bone classification, rest-pose extraction, and pose-driven linear blend skinning
//! for Project Zomboid's real Biped `.x` character meshes (`MaleBody.x`, `FemaleBody.x`).
use crate::mesh_pass::CharacterPose;

/// Maximum number of bones supported in the GPU skinning palette.
/// Both `MaleBody.x` and `FemaleBody.x` have 28 Biped bones.
pub const MAX_BONES: usize = 32;

/// Semantic body region for a Project Zomboid Biped bone (`Bip01_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoneRegion {
    Pelvis,
    Spine,
    Head,
    LeftArm,
    LeftForearm,
    RightArm,
    RightForearm,
    LeftThigh,
    LeftCalf,
    RightThigh,
    RightCalf,
    Other,
}

/// Classify a Project Zomboid Biped bone name into a semantic `BoneRegion`.
pub fn classify_bone_name(name: &str) -> BoneRegion {
    let lower = name.to_ascii_lowercase();
    if lower.contains("head") || lower.contains("neck") {
        BoneRegion::Head
    } else if lower.contains("_l_forearm")
        || lower.contains("_l_hand")
        || lower.contains("_l_finger")
    {
        BoneRegion::LeftForearm
    } else if lower.contains("_l_upperarm") || lower.contains("_l_clavicle") {
        BoneRegion::LeftArm
    } else if lower.contains("_r_forearm")
        || lower.contains("_r_hand")
        || lower.contains("_r_finger")
    {
        BoneRegion::RightForearm
    } else if lower.contains("_r_upperarm") || lower.contains("_r_clavicle") {
        BoneRegion::RightArm
    } else if lower.contains("_l_calf") || lower.contains("_l_foot") || lower.contains("_l_toe") {
        BoneRegion::LeftCalf
    } else if lower.contains("_l_thigh") {
        BoneRegion::LeftThigh
    } else if lower.contains("_r_calf") || lower.contains("_r_foot") || lower.contains("_r_toe") {
        BoneRegion::RightCalf
    } else if lower.contains("_r_thigh") {
        BoneRegion::RightThigh
    } else if lower.contains("pelvis") {
        BoneRegion::Pelvis
    } else if lower.contains("spine") || lower.contains("backpack") {
        BoneRegion::Spine
    } else {
        BoneRegion::Other
    }
}

/// Metadata for a single bone in a loaded character mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct BoneInfo {
    pub name: String,
    pub region: BoneRegion,
    /// Rest-pose joint pivot in normalized character-local space (`+X` forward, `+Y` left, `+Z` up).
    pub rest_pivot: [f32; 3],
}

/// Extracted character skeleton with key anatomical joint pivots in character-local space.
#[derive(Clone, Debug, PartialEq)]
pub struct Skeleton {
    pub bones: Vec<BoneInfo>,
    pub pelvis: [f32; 3],
    pub neck: [f32; 3],
    pub left_shoulder: [f32; 3],
    pub right_shoulder: [f32; 3],
    pub left_elbow: [f32; 3],
    pub right_elbow: [f32; 3],
    pub left_hip: [f32; 3],
    pub right_hip: [f32; 3],
    pub left_knee: [f32; 3],
    pub right_knee: [f32; 3],
}

impl Default for Skeleton {
    fn default() -> Self {
        Self {
            bones: Vec::new(),
            pelvis: [0.0, 0.0, 0.28],
            neck: [0.0, 0.0, 0.48],
            left_shoulder: [0.0, 0.09, 0.45],
            right_shoulder: [0.0, -0.09, 0.45],
            left_elbow: [0.0, 0.19, 0.45],
            right_elbow: [0.0, -0.19, 0.45],
            left_hip: [0.0, 0.05, 0.28],
            right_hip: [0.0, -0.05, 0.28],
            left_knee: [0.0, 0.05, 0.14],
            right_knee: [0.0, -0.05, 0.14],
        }
    }
}

impl Skeleton {
    /// Build a `Skeleton` from extracted `BoneInfo` entries, falling back to anatomical defaults
    /// for any joint not explicitly present in the model.
    pub fn from_bones(bones: Vec<BoneInfo>) -> Self {
        let mut skel = Self::default();
        for b in &bones {
            let lower = b.name.to_ascii_lowercase();
            if lower.contains("pelvis") {
                skel.pelvis = b.rest_pivot;
            } else if lower.contains("neck") {
                skel.neck = b.rest_pivot;
            } else if lower.contains("_l_upperarm") {
                skel.left_shoulder = b.rest_pivot;
            } else if lower.contains("_r_upperarm") {
                skel.right_shoulder = b.rest_pivot;
            } else if lower.contains("_l_forearm") {
                skel.left_elbow = b.rest_pivot;
            } else if lower.contains("_r_forearm") {
                skel.right_elbow = b.rest_pivot;
            } else if lower.contains("_l_thigh") {
                skel.left_hip = b.rest_pivot;
            } else if lower.contains("_r_thigh") {
                skel.right_hip = b.rest_pivot;
            } else if lower.contains("_l_calf") {
                skel.left_knee = b.rest_pivot;
            } else if lower.contains("_r_calf") {
                skel.right_knee = b.rest_pivot;
            }
        }
        skel.bones = bones;
        skel
    }
}

/// Column-major 4x4 identity matrix.
#[inline]
pub const fn mat4_identity() -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, // col 0
        0.0, 1.0, 0.0, 0.0, // col 1
        0.0, 0.0, 1.0, 0.0, // col 2
        0.0, 0.0, 0.0, 1.0, // col 3
    ]
}

/// Column-major 4x4 matrix multiplication `a * b`.
#[inline]
pub fn mat4_mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for col in 0..4 {
        for row in 0..4 {
            out[col * 4 + row] = a[row] * b[col * 4]
                + a[4 + row] * b[col * 4 + 1]
                + a[8 + row] * b[col * 4 + 2]
                + a[12 + row] * b[col * 4 + 3];
        }
    }
    out
}

/// Column-major 4x4 translation matrix.
#[inline]
pub fn mat4_translate(t: [f32; 3]) -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, // col 0
        0.0, 1.0, 0.0, 0.0, // col 1
        0.0, 0.0, 1.0, 0.0, // col 2
        t[0], t[1], t[2], 1.0, // col 3
    ]
}

/// Column-major 4x4 rotation around X (rotates `+Y` toward `+Z`).
#[inline]
pub fn mat4_rot_x(angle: f32) -> [f32; 16] {
    let (s, c) = angle.sin_cos();
    [
        1.0, 0.0, 0.0, 0.0, // col 0
        0.0, c, s, 0.0, // col 1
        0.0, -s, c, 0.0, // col 2
        0.0, 0.0, 0.0, 1.0, // col 3
    ]
}

/// Column-major 4x4 rotation around Y (rotates `+Z` toward `+X`).
#[inline]
pub fn mat4_rot_y(angle: f32) -> [f32; 16] {
    let (s, c) = angle.sin_cos();
    [
        c, 0.0, -s, 0.0, // col 0
        0.0, 1.0, 0.0, 0.0, // col 1
        s, 0.0, c, 0.0, // col 2
        0.0, 0.0, 0.0, 1.0, // col 3
    ]
}

/// Column-major 4x4 rotation around Z (rotates `+X` toward `+Y`).
#[inline]
pub fn mat4_rot_z(angle: f32) -> [f32; 16] {
    let (s, c) = angle.sin_cos();
    [
        c, s, 0.0, 0.0, // col 0
        -s, c, 0.0, 0.0, // col 1
        0.0, 0.0, 1.0, 0.0, // col 2
        0.0, 0.0, 0.0, 1.0, // col 3
    ]
}

/// Rotation matrix `rot` applied around a 3D pivot point `pivot`: `T(pivot) * rot * T(-pivot)`.
#[inline]
pub fn mat4_rotate_around(pivot: [f32; 3], rot: &[f32; 16]) -> [f32; 16] {
    let to_origin = mat4_translate([-pivot[0], -pivot[1], -pivot[2]]);
    let back = mat4_translate(pivot);
    mat4_mul(&back, &mat4_mul(rot, &to_origin))
}

/// Transform a 3D point by a column-major 4x4 matrix.
#[inline]
pub fn mat4_transform_point(m: &[f32; 16], p: [f32; 3]) -> [f32; 3] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

/// Compute the 32-bone column-major skinning palette for `skeleton` in `pose`.
///
/// Project Zomboid's `.x` body meshes are authored in T-pose (arms horizontal along `±Y`).
/// This lowers the arms into natural resting/walking/lunge/melee poses, swings the legs around
/// the hip pivots, and nods the head around the neck pivot.
pub fn compute_bone_matrices(skeleton: &Skeleton, pose: &CharacterPose) -> [[f32; 16]; MAX_BONES] {
    let mut mats = [mat4_identity(); MAX_BONES];

    // Drop T-pose arms ~72° down toward the sides, then apply pose pitch/yaw around the shoulder.
    const TPOSE_ARM_DROP: f32 = 1.24;

    let left_arm_rot = {
        let drop = mat4_rot_x(-TPOSE_ARM_DROP);
        let pitch = mat4_rot_y(-pose.left_arm_pitch);
        let yaw = mat4_rot_z(pose.left_arm_yaw);
        mat4_mul(&yaw, &mat4_mul(&pitch, &drop))
    };
    let left_arm_mat = mat4_rotate_around(skeleton.left_shoulder, &left_arm_rot);

    // Subtle forward elbow bend for natural arm silhouette.
    let left_forearm_bend = mat4_rotate_around(skeleton.left_elbow, &mat4_rot_y(-0.22));
    let left_forearm_mat = mat4_mul(&left_arm_mat, &left_forearm_bend);

    let right_arm_rot = {
        let drop = mat4_rot_x(TPOSE_ARM_DROP);
        let pitch = mat4_rot_y(-(pose.right_arm_pitch + pose.weapon_swing * 0.25));
        let yaw = mat4_rot_z(pose.right_arm_yaw + pose.weapon_swing * 0.2);
        mat4_mul(&yaw, &mat4_mul(&pitch, &drop))
    };
    let right_arm_mat = mat4_rotate_around(skeleton.right_shoulder, &right_arm_rot);

    let right_elbow_flex = if pose.has_weapon { -0.35 } else { -0.22 };
    let right_forearm_bend =
        mat4_rotate_around(skeleton.right_elbow, &mat4_rot_y(right_elbow_flex));
    let right_forearm_mat = mat4_mul(&right_arm_mat, &right_forearm_bend);

    // Legs swing forward/backward around the hip pivots.
    let left_leg_mat = mat4_rotate_around(skeleton.left_hip, &mat4_rot_y(-pose.left_leg_pitch));
    let left_knee_flex = pose.left_leg_pitch.max(0.0) * 0.35;
    let left_calf_mat = mat4_mul(
        &left_leg_mat,
        &mat4_rotate_around(skeleton.left_knee, &mat4_rot_y(left_knee_flex)),
    );

    let right_leg_mat = mat4_rotate_around(skeleton.right_hip, &mat4_rot_y(-pose.right_leg_pitch));
    let right_knee_flex = pose.right_leg_pitch.max(0.0) * 0.35;
    let right_calf_mat = mat4_mul(
        &right_leg_mat,
        &mat4_rotate_around(skeleton.right_knee, &mat4_rot_y(right_knee_flex)),
    );

    // Head nod & turn around the neck pivot.
    let head_rot = mat4_mul(&mat4_rot_z(pose.head_yaw), &mat4_rot_y(pose.head_pitch));
    let head_mat = mat4_rotate_around(skeleton.neck, &head_rot);

    for (idx, bone) in skeleton.bones.iter().enumerate().take(MAX_BONES) {
        mats[idx] = match bone.region {
            BoneRegion::LeftArm => left_arm_mat,
            BoneRegion::LeftForearm => left_forearm_mat,
            BoneRegion::RightArm => right_arm_mat,
            BoneRegion::RightForearm => right_forearm_mat,
            BoneRegion::LeftThigh => left_leg_mat,
            BoneRegion::LeftCalf => left_calf_mat,
            BoneRegion::RightThigh => right_leg_mat,
            BoneRegion::RightCalf => right_calf_mat,
            BoneRegion::Head => head_mat,
            BoneRegion::Pelvis | BoneRegion::Spine | BoneRegion::Other => mat4_identity(),
        };
    }

    mats
}

/// Build the column-major world model matrix placing a normalized character mesh (feet at `z = 0`,
/// pelvis near `z = 0.28`, head near `z = 0.58`) at `origin` with `pose`'s orientation and bob.
pub fn build_model_matrix(origin: [f32; 3], pose: &CharacterPose) -> [f32; 16] {
    let pivot_z = 0.28_f32;
    let body_rot = mat4_mul(
        &mat4_rot_z(pose.yaw),
        &mat4_mul(&mat4_rot_y(pose.body_pitch), &mat4_rot_x(pose.body_roll)),
    );

    // When prone/dead (body_pitch near pi/2), lower the body so it lies flat on the ground plane
    // instead of floating at pelvis height.
    let z_lift = if pose.is_dead || pose.body_pitch.abs() > 1.0 {
        0.045 - pivot_z
    } else {
        pose.pelvis_offset_z
    };

    let to_pivot = mat4_translate([0.0, 0.0, -pivot_z]);
    let to_world = mat4_translate([origin[0], origin[1], origin[2] + pivot_z + z_lift]);
    mat4_mul(&to_world, &mat4_mul(&body_rot, &to_pivot))
}

/// CPU linear-blend skinning helper matching `shader_3d.wgsl`'s `vs_skinned` (used in tests).
pub fn skin_point_cpu(
    pos: [f32; 3],
    bone_indices: [u32; 4],
    bone_weights: [f32; 4],
    bones: &[[f32; 16]; MAX_BONES],
) -> [f32; 3] {
    let wsum = bone_weights[0] + bone_weights[1] + bone_weights[2] + bone_weights[3];
    if wsum <= 1.0e-5 {
        return pos;
    }
    let mut out = [0.0f32; 3];
    for k in 0..4 {
        let w = bone_weights[k] / wsum;
        if w > 0.0 {
            let idx = (bone_indices[k] as usize).min(MAX_BONES - 1);
            let tp = mat4_transform_point(&bones[idx], pos);
            out[0] += tp[0] * w;
            out[1] += tp[1] * w;
            out[2] += tp[2] * w;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn bone_name_classification_covers_biped_skeleton() {
        assert_eq!(classify_bone_name("Bip01_Pelvis"), BoneRegion::Pelvis);
        assert_eq!(classify_bone_name("Bip01_Spine1"), BoneRegion::Spine);
        assert_eq!(classify_bone_name("Bip01_Head"), BoneRegion::Head);
        assert_eq!(classify_bone_name("Bip01_L_UpperArm"), BoneRegion::LeftArm);
        assert_eq!(classify_bone_name("Bip01_L_Hand"), BoneRegion::LeftForearm);
        assert_eq!(classify_bone_name("Bip01_R_UpperArm"), BoneRegion::RightArm);
        assert_eq!(
            classify_bone_name("Bip01_R_Forearm"),
            BoneRegion::RightForearm
        );
        assert_eq!(classify_bone_name("Bip01_L_Thigh"), BoneRegion::LeftThigh);
        assert_eq!(classify_bone_name("Bip01_L_Foot"), BoneRegion::LeftCalf);
        assert_eq!(classify_bone_name("Bip01_R_Thigh"), BoneRegion::RightThigh);
        assert_eq!(classify_bone_name("Bip01_R_Calf"), BoneRegion::RightCalf);
    }

    #[test]
    fn tpose_arms_drop_down_under_skinning() {
        let skel = Skeleton::from_bones(vec![
            BoneInfo {
                name: "Bip01_L_UpperArm".into(),
                region: BoneRegion::LeftArm,
                rest_pivot: [0.0, 0.09, 0.45],
            },
            BoneInfo {
                name: "Bip01_R_UpperArm".into(),
                region: BoneRegion::RightArm,
                rest_pivot: [0.0, -0.09, 0.45],
            },
        ]);
        let idle_pose = CharacterPose {
            yaw: 0.0,
            pelvis_offset_z: 0.0,
            body_pitch: 0.0,
            body_roll: 0.0,
            left_leg_pitch: 0.0,
            right_leg_pitch: 0.0,
            left_arm_pitch: 0.0,
            right_arm_pitch: 0.0,
            left_arm_yaw: 0.0,
            right_arm_yaw: 0.0,
            weapon_swing: 0.0,
            head_pitch: 0.0,
            head_yaw: 0.0,
            hit_flash: 0.0,
            has_weapon: false,
            is_dead: false,
        };
        let mats = compute_bone_matrices(&skel, &idle_pose);
        // Left hand in T-pose at y = +0.28, z = 0.45 should drop well below shoulder height.
        let l_hand = skin_point_cpu([0.0, 0.28, 0.45], [0, 0, 0, 0], [1.0, 0.0, 0.0, 0.0], &mats);
        let r_hand = skin_point_cpu(
            [0.0, -0.28, 0.45],
            [1, 0, 0, 0],
            [1.0, 0.0, 0.0, 0.0],
            &mats,
        );
        assert!(l_hand[2] < 0.30, "left hand should drop: {l_hand:?}");
        assert!(r_hand[2] < 0.30, "right hand should drop: {r_hand:?}");
        assert!(l_hand[1] > 0.0 && r_hand[1] < 0.0);
    }

    #[test]
    fn dead_pose_model_matrix_lays_body_flat_near_ground() {
        let dead_pose = CharacterPose {
            yaw: 0.0,
            pelvis_offset_z: -0.21,
            body_pitch: FRAC_PI_2,
            body_roll: 0.0,
            left_leg_pitch: 0.0,
            right_leg_pitch: 0.0,
            left_arm_pitch: 0.0,
            right_arm_pitch: 0.0,
            left_arm_yaw: 0.0,
            right_arm_yaw: 0.0,
            weapon_swing: 0.0,
            head_pitch: 0.0,
            head_yaw: 0.0,
            hit_flash: 0.0,
            has_weapon: false,
            is_dead: true,
        };
        let model = build_model_matrix([10.0, 20.0, 0.0], &dead_pose);
        let feet = mat4_transform_point(&model, [0.0, 0.0, 0.0]);
        let head = mat4_transform_point(&model, [0.0, 0.0, 0.58]);
        assert!(
            (feet[2] - head[2]).abs() < 0.05,
            "dead body should lie flat: feet={feet:?} head={head:?}"
        );
        assert!(head[2] < 0.12 && feet[2] < 0.12);
        assert!(head[0] > feet[0] + 0.4, "head should extend along +X yaw=0");
    }
}
