//! Keyboard/mouse reticle projection for the controlled local human.
use crate::zombie::iso::vector2::Vector2;

/// zombie.characters.IsoPlayer.calculateAimVector and IsoUtils.XToIso/YToIso.
/// Coordinates are already converted into the original offscreen pixel space
/// by the host. Tile scale is two, as in the installed HD tile definitions.
pub fn mouse_aim_vector(reticle: [i32; 2], camera_offset: [f32; 2], position: [f32; 3]) -> Vector2 {
    // IsoGameCharacter.getAimOriginPosZ uses getChestHeight() = 0.495.
    let floor = position[2] + 0.495f32;
    let px = reticle[0] as f32 + camera_offset[0];
    let py = reticle[1] as f32 + camera_offset[1];
    let x = (px + 2.0 * py) / 128.0 + 3.0 * floor;
    let y = (px - 2.0 * py) / -128.0 + 3.0 * floor;
    let mut v = Vector2::new(x - position[0], y - position[1]);
    v.normalize();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reticle_projection_uses_chest_and_camera_offset() {
        let p = [10.0, 20.0, 1.0];
        let a = mouse_aim_vector([300, 400], [-1000.0, 200.0], p);
        let b = mouse_aim_vector([500, 600], [-1200.0, 0.0], p);
        assert_eq!(a, b);
        assert!((a.get_length() - 1.0).abs() < 1e-5);
        let east = mouse_aim_vector([64, 32], [0.0, -95.04], [0.0, 0.0, 0.0]);
        assert!(east.x > 0.999 && east.y.abs() < 1e-5);
    }
}
