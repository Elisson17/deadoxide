//! `zombie.randomizedWorld`: the building, zone, vehicle and dead survivor stories the world rolls as chunks load.
//!
//! Ported: every story class's construction (`constructors.rs`, generated from the decompiled Java by
//! `tools/gen_randomized_world.py`), the lists `IsoWorld.init` fills (`registry.rs`), the bases' `isTimeValid`,
//! `getChance`, `getMinZoneWidth/Height` (`story.rs`), RandomizedBuildingBase.initAllRBMapChance, the shared weighted
//! `getRandomStory`, and the zone story selection (`zone_story.rs`). Proven by the oracle case `randomizedworld`.
//! NOT PORTED: what a story does (`randomizeBuilding`, `randomizeZoneStory`, `randomizeVehicleStory`,
//! `randomizeDeadSurvivor` and their helpers in RandomizedWorldBase), the building and vehicle story selection
//! (RandomizedBuildingBase.ChunkLoaded, RandomizedVehicleStoryBase.doRandomStory, RBBasic's dead survivor pick) and
//! randomizedRanch: see docs/COMPATIBILITY.md, randomizedWorld.
pub mod constructors;
pub mod registry;
pub mod story;
pub mod zone_story;

pub use constructors::construct;
pub use registry::{RandomizedWorldRegistry, StoryList};
pub use story::{JavaValue, RandomizedStory, StoryKind};
