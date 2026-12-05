//! Multi-chunk streaming window tracker (`ChunkWindow`) for seamless movement beyond a single cell.
use serde::{Deserialize, Serialize};

/// Project Zomboid build 42 chunk width in world tiles (`IsoChunk.WIDTH = 8`).
pub const CHUNK_TILES: i32 = 8;

/// Tracks the currently loaded square region around `(center_cx, center_cy)` and reports when the
/// player crosses enough chunks to trigger a seamless region reload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkWindow {
    pub center_cx: i32,
    pub center_cy: i32,
    pub radius_chunks: i32,
    pub reload_threshold: i32,
}

impl ChunkWindow {
    pub fn around_tile(x: f32, y: f32, radius_chunks: i32) -> Self {
        Self {
            center_cx: (x.floor() as i32).div_euclid(CHUNK_TILES),
            center_cy: (y.floor() as i32).div_euclid(CHUNK_TILES),
            radius_chunks: radius_chunks.max(2),
            reload_threshold: 2,
        }
    }

    /// World tile bounds `(x0, y0, x1, y1)` covered by the current chunk window.
    pub fn tile_bounds(&self) -> (i32, i32, i32, i32) {
        let x0 = (self.center_cx - self.radius_chunks) * CHUNK_TILES;
        let y0 = (self.center_cy - self.radius_chunks) * CHUNK_TILES;
        let x1 = (self.center_cx + self.radius_chunks + 1) * CHUNK_TILES;
        let y1 = (self.center_cy + self.radius_chunks + 1) * CHUNK_TILES;
        (x0, y0, x1, y1)
    }

    /// Update the window with the player's current world tile `(x, y)`.
    /// Returns `Some((x0, y0, x1, y1))` when the player moved at least `reload_threshold` chunks
    /// away from the window center and the map region should be streamed/reloaded.
    pub fn update(&mut self, x: f32, y: f32) -> Option<(i32, i32, i32, i32)> {
        let cx = (x.floor() as i32).div_euclid(CHUNK_TILES);
        let cy = (y.floor() as i32).div_euclid(CHUNK_TILES);
        if (cx - self.center_cx).abs() >= self.reload_threshold
            || (cy - self.center_cy).abs() >= self.reload_threshold
        {
            self.center_cx = cx;
            self.center_cy = cy;
            Some(self.tile_bounds())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_window_reloads_when_crossing_threshold() {
        let mut w = ChunkWindow::around_tile(8100.5, 11600.5, 4);
        assert_eq!(w.update(8105.0, 11604.0), None);
        let next = w.update(8120.0, 11600.5);
        assert!(next.is_some());
        let (x0, y0, x1, y1) = next.unwrap();
        assert!(x0 < 8120 && x1 > 8120);
        assert!(y0 < 11600 && y1 > 11600);
    }
}
