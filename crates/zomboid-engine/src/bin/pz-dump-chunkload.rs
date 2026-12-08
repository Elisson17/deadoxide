//! `pz-dump chunkload <root> <save> <worldXa> <worldYa> <chunkGridWidth> <minX> <minY> <maxX> <maxY>`: the chunk data a
//! single-player Continue loads, in the port's World Streamer order (CellLoader.LoadCellBinaryChunk's jobs through
//! WorldStreamer.threadLoop, as `cellload` proves it), each chunk loaded and passed through
//! IsoChunk.loadInWorldStreamerThread, printed as tests/original_probe/ChunkLoadProbe.java prints the original's: the
//! `chunksave` dump of the chunk, then one M line per square (properties, hasTypes, collide/path/vision matrices).
//! The world is the oracle server's (as `chunksave` builds it) and Rand is java.util.Random(12345) before the first load.
use std::fmt::Write as _;
use std::path::Path;

use zomboid_engine::java;
use zomboid_engine::zombie::basements::Basements;
use zomboid_engine::zombie::core::math::pz_math::fastfloor;
use zomboid_engine::zombie::core::random::rand_abstract::RandAbstract;
use zomboid_engine::zombie::core::tile_property_alias_map::TilePropertyAliasMap;
use zomboid_engine::zombie::inventory::inventory_item::ItemFactory;
use zomboid_engine::zombie::inventory::inventory_item_factory::InventoryItemFactory;
use zomboid_engine::zombie::iso::cell_loader::{self, load_cell_binary_chunk_cell, LoadContext};
use zomboid_engine::zombie::iso::chunk_save::SaveLoadContext;
use zomboid_engine::zombie::iso::iso_chunk::IsoChunk;
use zomboid_engine::zombie::iso::iso_chunk_map::ChunkStatics;
use zomboid_engine::zombie::iso::iso_meta_grid::{AlarmSettings, IsoMetaGrid};
use zomboid_engine::zombie::iso::iso_world::{
    self, TileDefinitions, VANILLA_TILE_DEFINITION_FILES,
};
use zomboid_engine::zombie::iso::sprite::iso_sprite_manager::IsoSpriteManager;
use zomboid_engine::zombie::iso::world_streamer::{ChunkLoadHost, WorldStreamer};
use zomboid_engine::zombie::radio::media::recorded_media::RecordedMedia;
use zomboid_engine::zombie::scripting::script_manager::ScriptManager;
use zomboid_engine::zombie::scripting::sprite_config::init_scripts_post_tile_def;
use zomboid_engine::zombie::world::dictionary_data::DictionaryData;

use crate::save_dump;

/// What the per-chunk load reads: the oracle server's world.
struct World<'a> {
    save: &'a Path,
    sprites: &'a mut IsoSpriteManager,
    alias: &'a TilePropertyAliasMap,
    defs: &'a TileDefinitions,
    dictionary: &'a DictionaryData,
    items: &'a dyn ItemFactory,
    meta_grid: &'a mut IsoMetaGrid,
    rand: &'a mut RandAbstract<java::Random>,
}

/// INTEGRATION: replace with iso_chunk_load::load_chunk
///
/// Stand-in for zombie.iso.IsoChunk.LoadChunk(wx, wy, null) until the ported LoadChunk exists: the save's
/// map/<wx>/<wy>.bin through IsoChunk::load_from_disk_or_buffer, else (LoadBrandNew) CellLoader.LoadCellBinaryChunk over
/// the 2x2 generation block (`WorldGenUtils.getCornerOfGeneration`: floorDiv(w, 2) * 2), in the original's order, the
/// other three chunks dropped. NOT here: Blam/BackupBlam after a failed load, WorldGenChunk.generateChunks,
/// Basements.onNewChunkLoaded, addZombies, ZoneGenerator.genForaging.
fn load_chunk(w: &mut World, wx: i32, wy: i32) -> Result<IsoChunk, String> {
    let path = w
        .save
        .join("map")
        .join(wx.to_string())
        .join(format!("{wy}.bin"));
    if path.exists() {
        let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let has_lot_header = w.meta_grid.get_header(wx * 8 / 256, wy * 8 / 256).is_some();
        let mut ctx = SaveLoadContext {
            sprites: &mut *w.sprites,
            alias: w.alias,
            dictionary: w.dictionary,
            items: w.items,
            meta_grid: &mut *w.meta_grid,
            rand: &mut *w.rand,
            has_lot_header,
        };
        return IsoChunk::load_from_disk_or_buffer(&data, wx, wy, &mut ctx);
    }
    let mut ctx = LoadContext {
        sprites: &mut *w.sprites,
        alias: w.alias,
        glass_removed_window_sprite_map: &w.defs.glass_removed_window_sprite_map,
        smashed_window_sprite_map: &w.defs.smashed_window_sprite_map,
        meta_grid: &mut *w.meta_grid,
        rand: &mut *w.rand,
        // LockedHouses is 6 in the dedicated server's default sandbox preset, which the probe runs under.
        locked_houses: 6,
        missing_tiles: Vec::new(),
        lotpack_cache: None,
    };
    let (wx_t, wy_t) = (wx.div_euclid(2) * 2, wy.div_euclid(2) * 2);
    let mut this = IsoChunk::new(wx, wy);
    for i in wx_t..wx_t + 2 {
        for j in wy_t..wy_t + 2 {
            let mut errors = Vec::new();
            if i == wx && j == wy {
                cell_loader::load_cell_binary_chunk(&mut ctx, i, j, &mut this, &mut errors);
            } else {
                let mut c = IsoChunk::new(i, j);
                cell_loader::load_cell_binary_chunk(&mut ctx, i, j, &mut c, &mut errors);
            }
            for e in errors {
                eprintln!("chunk {i},{j}: {e}");
            }
        }
    }
    Ok(this)
}

/// The World Streamer's calls: the data load through `load_chunk`, loadInWorldStreamerThread on the loaded chunk, the
/// dump once the next job starts (or the streamer is done).
struct Host<'a> {
    world: World<'a>,
    pending: Option<IsoChunk>,
    out: String,
}

impl Host<'_> {
    fn flush(&mut self) {
        let Some(mut ch) = self.pending.take() else {
            return;
        };
        if ch.save.is_none() {
            ch.save = Some(Box::default());
        }
        save_dump::chunk(
            &mut self.out,
            self.world.sprites,
            self.world.dictionary,
            &ch,
        );
        for z in ch.get_min_level()..=ch.get_max_level() {
            for i in 0..64 {
                let Some(sq) = ch.get_grid_square(i % 8, i / 8, z) else {
                    continue;
                };
                let flags: Vec<&str> = sq
                    .properties
                    .get_flags_list()
                    .iter()
                    .map(|f| f.name())
                    .collect();
                let _ = write!(
                    self.out,
                    "M\t{}\t{}\t{}\t{}\t",
                    sq.x,
                    sq.y,
                    sq.z,
                    flags.join(",")
                );
                for k in sq.properties.get_property_names(self.world.alias) {
                    let _ = write!(
                        self.out,
                        "{k}={};",
                        sq.properties.get(self.world.alias, k).unwrap_or("null")
                    );
                }
                let _ = writeln!(
                    self.out,
                    "\t{:x}\t{:x}\t{:x}\t{:x}",
                    sq.has_types, sq.collide_matrix, sq.path_matrix, sq.vision_matrix
                );
            }
        }
    }
}

impl ChunkLoadHost for Host<'_> {
    fn load_chunk(&mut self, _c: &mut IsoChunk, wx: i32, wy: i32) -> bool {
        self.flush();
        match load_chunk(&mut self.world, wx, wy) {
            Ok(ch) => {
                self.pending = Some(ch);
                true
            }
            Err(e) => {
                let _ = writeln!(self.out, "K\t{wx}\t{wy}\tFAIL\t{e}");
                // the original's LoadChunk goes on with Blam + LoadBrandNew (not modelled here)
                true
            }
        }
    }
    fn vehicles_load_chunk(&mut self, _c: &mut IsoChunk) {}
    fn load_in_world_streamer_thread(&mut self, _c: &mut IsoChunk) {
        if let Some(ch) = self.pending.as_mut() {
            let rand = &mut *self.world.rand;
            ch.load_in_world_streamer_thread(
                self.world.sprites,
                self.world.meta_grid,
                self.world.alias,
                &mut |n| rand.next(n),
            );
        }
    }
    fn do_load_gridsquare(&mut self, _c: &mut IsoChunk) {}
    fn set_cache(&mut self, _c: &mut IsoChunk) {}
    fn update_buildings(&mut self, _c: &mut IsoChunk) {}
    fn debug_log(&mut self, line: &str) {
        eprintln!("{line}");
    }
    fn on_post_map_load(&mut self, _wx: i32, _wy: i32) {}
}

/// The sprites as IsoWorld.init leaves them (`IsoWorld::init_with_worldgen_bounds`): the vanilla tile definitions with the
/// entity names as `EntityScriptName` values, ScriptManager.PostTileDefinitions (SpriteConfig of the entity scripts),
/// IsoWorld.loadedTileDefinitions (the server has no textures).
fn tile_definitions(
    root: &Path,
    scripts: &ScriptManager,
) -> Result<(IsoSpriteManager, TilePropertyAliasMap, TileDefinitions), String> {
    let mut files = Vec::new();
    for (f, n) in VANILLA_TILE_DEFINITION_FILES {
        let p = root.join("media").join(f);
        files.push((
            f,
            n,
            std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?,
        ));
    }
    let mut defs = TileDefinitions::default();
    let mut alias = TilePropertyAliasMap::default();
    let mut sm = IsoSpriteManager::new();
    for (f, n, data) in &files {
        if let Err(e) = defs.load_tile_definitions_property_strings(data, f, *n) {
            eprintln!("PROBE strings {f}: {e}");
        }
    }
    defs.set_custom_property_values()?;
    let entity_names: Vec<String> = scripts.entities.iter().map(|e| e.name.clone()).collect();
    defs.generate_tile_property_lookup_tables(&mut alias, &entity_names);
    for (f, n, data) in &files {
        if let Err(e) = iso_world::load_tile_definitions(&mut sm, &alias, data, f, *n) {
            eprintln!("PROBE load {f}: {e}");
        }
    }
    iso_world::register_fake_jumbo_tree(&mut sm, &alias, 7);
    sm.add_sprite("media/ui/missing-tile.png");
    let entities: Vec<_> = scripts
        .entities
        .iter()
        .map(|e| (e.name.clone(), e.sprite_config.clone()))
        .collect();
    for name in init_scripts_post_tile_def(&mut sm, &alias, &entities) {
        eprintln!("SpriteConfig of entity {name} not applied");
    }
    defs.loaded_tile_definitions(&mut sm, &alias, &|_| false)?;
    Ok((sm, alias, defs))
}

pub fn chunkload(root: &Path, save: &Path, args: &[String]) -> Result<String, String> {
    let n: Vec<i32> = args
        .iter()
        .map(|s| s.parse::<i32>().map_err(|e| format!("{s}: {e}")))
        .collect::<Result<_, _>>()?;
    let [xa, ya, width, min_x, min_y, max_x, max_y] = n[..] else {
        return Err(
            "chunkload: <worldXa> <worldYa> <chunkGridWidth> <minX> <minY> <maxX> <maxY>".into(),
        );
    };
    // the oracle server's world, as `chunksave` builds it
    let media = root.join("media");
    let scripts = ScriptManager::load(root)?;
    let (mut sm, alias, defs) = tile_definitions(root, &scripts)?;
    let mut g = IsoMetaGrid::default();
    let dirs = IsoMetaGrid::lot_directories(&media, "Muldraugh, KY");
    g.create_step1(&media, &dirs, (-250, -250, 250, 250))?;
    for e in g.load_all_cells(&mut |_| 1, &mut |_, _| Vec::new()) {
        eprintln!("{e}");
    }
    let alarm = AlarmSettings {
        last_stand: false,
        power_grid_exists: true,
        alarm: 1,
        alarm_decay: 1,
    };
    g.create_step2(&alarm, &mut |_| 1, &mut |a, _| a);
    let seed = java::string_hash_code("DeadOxideOracle") as i64;
    Basements::before_load_meta_grid(&media, &mut g, &dirs, seed)?;
    let dict_path = save.join("WorldDictionary.bin");
    let dictionary = DictionaryData::load_from_byte_buffer(
        &std::fs::read(&dict_path).map_err(|e| format!("{}: {e}", dict_path.display()))?,
    )?;
    let media_path = save.join("recorded_media.bin");
    let recorded_media = RecordedMedia::load(
        &std::fs::read(&media_path).map_err(|e| format!("{}: {e}", media_path.display()))?,
    )?;
    let lua_path = media.join("lua/shared/RecordedMedia/recorded_media.lua");
    let factory = InventoryItemFactory::new(
        &dictionary,
        &scripts,
        recorded_media,
        &std::fs::read_to_string(&lua_path).map_err(|e| format!("{}: {e}", lua_path.display()))?,
    );
    let mut rand = RandAbstract::new(java::Random::new(12345));

    // the port's job order: CellLoader.LoadCellBinaryChunk's chunk map jobs, then WorldStreamer.threadLoop
    let (wx, wy) = (fastfloor(xa as f32 / 8.0), fastfloor(ya as f32 / 8.0));
    let mut st = ChunkStatics {
        chunk_grid_width: width,
        chunk_width_in_tiles: width * 8,
        world_xa: xa,
        world_ya: ya,
        ..ChunkStatics::default()
    };
    let mut h = Host {
        world: World {
            save,
            sprites: &mut sm,
            alias: &alias,
            defs: &defs,
            dictionary: &dictionary,
            items: &factory,
            meta_grid: &mut g,
            rand: &mut rand,
        },
        pending: None,
        out: String::new(),
    };
    // zombie.iso.IsoMetaGrid.isValidChunk over the given bounds
    let valid = |x: i32, y: i32| {
        let (x, y) = (x * 8, y * 8);
        x >= min_x * 256 && x < (max_x + 1) * 256 && y >= min_y * 256 && y < (max_y + 1) * 256
    };
    load_cell_binary_chunk_cell(&mut st, &mut h, valid, false, false, wx, wy)?;
    let players = [None; 4];
    while st.streamer.is_busy() {
        WorldStreamer::thread_loop(&mut st, &players, &mut h)?;
    }
    h.flush();
    Ok(h.out)
}
