//! `zomboid-render`: 2D isometric world pass, 3D skinned character/zombie meshes, lighting & weather.
use zomboid_game::{GameSnapshot, ZombieStateKind};
use zomboid_scene::scene::{Instance, Scene};

/// Build dynamic isometric entity markers for the player and all live/dead zombies in `snap`.
/// Replaced by the 3D skinned mesh pass in Phase 2.
pub fn entity_markers(scene: &Scene, snap: &GameSnapshot) -> Vec<Instance> {
    let mut out = Vec::with_capacity(1 + snap.zombies.len());
    let p = &snap.player;
    out.push(scene.marker("__player", p.x, p.y, p.z));
    for z in &snap.zombies {
        let mut inst = scene.marker("__player", z.x, z.y, z.z);
        if z.state == ZombieStateKind::Dead {
            // Lying corpse silhouette until 3D ragdoll/corpse mesh pass lands
            inst.rect = [inst.rect[0] - 12.0, inst.rect[1] + 72.0, 48.0, 24.0];
        }
        out.push(inst);
    }
    out
}
