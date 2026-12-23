//! Corpses on the map (`IsoGridSquare.staticMovingObjects`): those a chunk's save holds, and those zombies leave.
use super::{InventoryItemFactory, Scene};
use zomboid_engine::zombie::core::skinnedmodel::population::{
    clothing_decals::ClothingDecals, zombie_outfits::OutfitGarment,
};
use zomboid_engine::zombie::inventory::runtime::{corpse_inventory::dress_corpse, Scripts};
use zomboid_engine::zombie::iso::objects::iso_dead_body::IsoDeadBody;

/// A zombie that became a corpse, on its way to the scene that owns the chunks.
#[derive(Clone, Debug)]
pub struct CorpseDrop {
    pub at: (i32, i32, i32),
    pub body: IsoDeadBody,
    /// What the zombie wore: made into items here, where the save's dictionary is.
    pub garments: Vec<OutfitGarment>,
    pub seed: i64,
}

impl Scene {
    /// `new IsoDeadBody(died)`: `sq.getStaticMovingObjects().add(this)`. Without a save there is no dictionary to make the
    /// clothes with, and the corpse is naked.
    pub fn add_corpse_unrebuilt(&mut self, drop: &CorpseDrop) -> Result<(), String> {
        let (x, y, z) = drop.at;
        let key = (x.div_euclid(8), y.div_euclid(8));
        let st = self.state.as_mut().ok_or("no scene for the corpse")?;
        let mut body = drop.body.clone();
        let stream = st.stream.as_ref();
        if let Some((stream, sv)) = stream.and_then(|s| Some((s, s.save.as_ref()?))) {
            let factory = InventoryItemFactory::new(
                &sv.dictionary,
                &sv.scripts,
                sv.recorded_media.clone(),
                &sv.recorded_media_lua,
            );
            let mut scripts = Scripts::from_dictionary(&sv.scripts, &sv.dictionary);
            // `ClothingDecals.instance`, read once
            static DECALS: std::sync::OnceLock<Option<ClothingDecals>> = std::sync::OnceLock::new();
            let decals = DECALS
                .get_or_init(|| ClothingDecals::init(&stream.root))
                .clone();
            for e in dress_corpse(
                &mut body,
                &drop.garments,
                &mut scripts,
                &factory,
                decals,
                drop.seed,
            )? {
                log::warn!("a corpse without {e}");
            }
        }
        let chunk = match st.chunk_index.get(&key) {
            Some(&i) => st.chunks.get_mut(i),
            None => st.stream.as_mut().and_then(|s| s.parked.get_mut(&key)),
        };
        chunk
            .and_then(|c| c.get_grid_square_mut(x.rem_euclid(8), y.rem_euclid(8), z))
            .ok_or("the corpse's square is not resident")?
            .add_static_moving_object(body);
        self.touch_window_square(drop.at);
        Ok(())
    }

    /// The corpses of a resident chunk.
    pub fn corpses(&self, chunk: (i32, i32)) -> impl Iterator<Item = &IsoDeadBody> {
        self.state
            .as_ref()
            .and_then(|st| st.chunks.get(*st.chunk_index.get(&chunk)?))
            .into_iter()
            .flat_map(|c| {
                (c.get_min_level()..=c.get_max_level()).flat_map(move |z| {
                    (0..64).filter_map(move |i| c.get_grid_square(i % 8, i / 8, z)?.save.as_ref())
                })
            })
            .flat_map(|s| &s.static_moving_objects)
    }
}
