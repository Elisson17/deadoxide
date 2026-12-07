//! zombie.core.textures.NinePatchTexture: the patch sizes setImageData reads from the image's marker row and column,
//! and the size getters. Not ported: getSharedTexture (ZomboidFileSystem lookup and NinePatchTextureAssetManager load;
//! note the original returns null on the call that starts the load, the texture only from the next call), the
//! TextureID/Texture it makes from the inner image, and render/renderPatch (SpriteRenderer.render with UVs, which the
//! port's SpriteRenderer does not have).
use crate::zombie::core::textures::image_data::ImageData;

/// zombie.core.textures.NinePatchTexture: its asset path, `widths`/`heights` of the nine patches (TOP_LEFT 0 ..
/// BOTTOM_RIGHT 8) and the Asset readiness `isReady` reads (`state == READY || isDefered`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NinePatchTexture {
    pub path: String,
    pub widths: [i32; 9],
    pub heights: [i32; 9],
    pub ready: bool,
}

/// zombie.core.math.PZMath.max(int, int, int): `max(a, max(b, c))`
fn max3(a: i32, b: i32, c: i32) -> i32 {
    let bc = if b > c { b } else { c };
    if a > bc {
        a
    } else {
        bc
    }
}

impl NinePatchTexture {
    /// zombie.core.textures.NinePatchTexture.NinePatchTexture(AssetPath, AssetManager): the path, zero sizes, not ready.
    pub fn new(path: &str) -> NinePatchTexture {
        NinePatchTexture {
            path: path.to_string(),
            ..Default::default()
        }
    }

    /// zombie.core.textures.NinePatchTexture.setImageData, the patch sizes: the first opaque (alpha >= 128) pixel of
    /// row 0 after a run starts the stretch column, the next transparent one ends it (both minus the 1-pixel marker
    /// inset, floored at 0); the same down column 0 (stride `data.width`, the power-of-two width) for the rows. `start
    /// == 0` doubles as "not started", as in the original. The inner image copy and its TextureID are not ported.
    pub fn set_image_data(&mut self, img: &ImageData) {
        let bb = &img.data;
        let alpha_at = |i: usize| bb.get(i).copied().unwrap_or(0) as i32;
        let mut start = 0;
        let mut end = img.width;
        for x in 0..img.width {
            let alpha = alpha_at(x as usize * 4 + 3);
            if alpha < 128 {
                if start != 0 {
                    end = x;
                    break;
                }
            } else if start == 0 {
                start = x;
            }
        }
        start = (start - 1).max(0);
        end = (end - 1).max(0);
        for i in [0, 3, 6] {
            self.widths[i] = start;
            self.widths[i + 1] = end - start;
            self.widths[i + 2] = img.width - 1 - end;
        }
        start = 0;
        end = img.height;
        for y in 0..img.height {
            let alpha = alpha_at(3 + y as usize * 4 * img.width_hw as usize);
            if alpha < 128 {
                if start != 0 {
                    end = y;
                    break;
                }
            } else if start == 0 {
                start = y;
            }
        }
        start = (start - 1).max(0);
        end = (end - 1).max(0);
        for i in 0..3 {
            self.heights[i] = start;
            self.heights[i + 3] = end - start;
            self.heights[i + 6] = img.height - 1 - end;
        }
    }

    /// zombie.core.textures.NinePatchTexture.getColumnWidth (None: the IllegalArgumentException of another column)
    pub fn get_column_width(&self, column: i32) -> Option<i32> {
        let w = &self.widths;
        match column {
            0 => Some(max3(w[0], w[3], w[6])),
            1 => Some(max3(w[1], w[4], w[7])),
            2 => Some(max3(w[2], w[5], w[8])),
            _ => None,
        }
    }

    /// zombie.core.textures.NinePatchTexture.getRowHeight (None: the IllegalArgumentException of another row)
    pub fn get_row_height(&self, row: i32) -> Option<i32> {
        let h = &self.heights;
        match row {
            0 => Some(max3(h[0], h[1], h[2])),
            1 => Some(max3(h[3], h[4], h[5])),
            2 => Some(max3(h[6], h[7], h[8])),
            _ => None,
        }
    }

    /// zombie.core.textures.NinePatchTexture.getMinWidth: the three column widths summed
    pub fn get_min_width(&self) -> i32 {
        (0..3).filter_map(|c| self.get_column_width(c)).sum()
    }

    /// zombie.core.textures.NinePatchTexture.getMinHeight: the three row heights summed
    pub fn get_min_height(&self) -> i32 {
        (0..3).filter_map(|r| self.get_row_height(r)).sum()
    }

    /// zombie.asset.Asset.isReady
    pub fn is_ready(&self) -> bool {
        self.ready
    }
}
