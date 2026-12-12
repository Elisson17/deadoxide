//! zombie.worldMap.WorldMapImages: the static `s_filenameToImages` cache and `Reset`.
//!
//! Ported: the cache and `Reset`. PLACEHOLDER: the images themselves (pyramid textures, `destroy` on the render
//! context) belong to client rendering; an entry here only records that the file's images were made.
use std::collections::BTreeMap;

/// zombie.worldMap.WorldMapImages (the part `Reset` reaches: `destroy`, a texture release the port has no GL for)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorldMapImages {
    pub filename: String,
}

/// zombie.worldMap.WorldMapImages.s_filenameToImages
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorldMapImagesCache {
    pub filename_to_images: BTreeMap<String, WorldMapImages>,
}

impl WorldMapImagesCache {
    /// zombie.worldMap.WorldMapImages.Reset: destroy every entry, then clear the map
    pub fn reset(&mut self) {
        // images.destroy(): PLACEHOLDER, no GPU resources are held
        self.filename_to_images.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // WorldMapImages.Reset (decompiled/zombie/worldMap/WorldMapImages.java): s_filenameToImages.clear()
    #[test]
    fn reset_empties_the_cache() {
        let mut c = WorldMapImagesCache::default();
        c.filename_to_images.insert(
            "a".into(),
            WorldMapImages {
                filename: "a".into(),
            },
        );
        c.reset();
        assert!(c.filename_to_images.is_empty());
    }
}
