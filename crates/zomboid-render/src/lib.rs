//! `zomboid-render`: 2D isometric world pass, 3D skinned character/zombie meshes, lighting & weather.
pub mod anim_clips;
pub mod asset_models;
pub mod lighting;
pub mod mesh_pass;
pub mod skinning;

pub use anim_clips::{load_x_anim_clip, BoneKeyframe, LoadedAnimClip, LoadedAnimSet};

pub use asset_models::{
    find_body_texture, load_png_rgba, load_x_model, DecodedTexture, GameCharacterAssets,
    GpuBodyTexture, GpuSkinnedMesh, LoadedModelData, SkinnedVertex, CHARACTER_HEIGHT_LEVELS,
};
pub use lighting::{lighting_from_climate, shade_color, LightingParams, SceneUniform};
pub use mesh_pass::{
    build_scene_vertices, build_scene_vertices_with_mesh, iso_depth, load_assimp_mesh, project_iso,
    CharacterPalette, CharacterPose, CharacterRenderer, ImportedMesh, MeshTriangle, Vertex3D,
    DEPTH_FORMAT, MAX_VERTICES,
};
pub use skinning::{
    build_model_matrix, classify_bone_name, compute_bone_matrices, BoneInfo, BoneRegion, Skeleton,
    MAX_BONES,
};

use zomboid_game::{GameSnapshot, ZombieStateKind};
use zomboid_scene::scene::{Instance, Scene};

/// Build dynamic isometric entity markers for the player and all live/dead zombies in `snap`.
/// Kept for compatibility with the 2D marker path while `CharacterRenderer` provides the 3D pass.
pub fn entity_markers(scene: &Scene, snap: &GameSnapshot) -> Vec<Instance> {
    let mut out = Vec::with_capacity(1 + snap.zombies.len());
    let p = &snap.player;
    out.push(scene.marker("__player", p.x, p.y, p.z));
    for z in &snap.zombies {
        let mut inst = scene.marker("__player", z.x, z.y, z.z);
        if z.state == ZombieStateKind::Dead {
            // Lying corpse silhouette for the 2D marker fallback
            inst.rect = [inst.rect[0] - 12.0, inst.rect[1] + 72.0, 48.0, 24.0];
        }
        out.push(inst);
    }
    out
}
