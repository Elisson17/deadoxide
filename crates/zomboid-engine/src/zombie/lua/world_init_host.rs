//! The MenuSession as the host of `IsoWorld.init` (single player), for the loading thread's `iso_world_init`.
//! Real: the save's files (`map_ver.bin` → `Core.gameMap`, the world version, `map_worldgen.bin` through
//! `WorldGenParams.load`, `map_sand.bin` through `SandboxOptions.load` into `SandboxOptions.instance` and Lua's
//! `SandboxVars`, `map_t.bin` through `GameTime.load`, `map_meta.bin` through `IsoMetaGrid.load`), the meta grid of the
//! save's map (`IsoMetaGrid.CreateStep1` with every cell's lot header, `CreateStep2` with the loaded sandbox settings),
//! `PlayerDBHelper.isPlayerAlive`, `LoadPlayerForInfo` (`map_p.bin`, else the player's row of `players.db`) with
//! IsoChunkMap's statics it writes, translations, media paths, the clock; `CellLoader.LoadCellBinaryChunk` (the new
//! cell, its chunk maps, the chunk jobs of the World Streamer, run to the end at `WorldStreamer.isBusy`) and
//! `setChunkDirect` for each loaded chunk after `IsoChunk.loadGridSquare.copyTo`. The chunks' data (squares,
//! objects, vehicles) is NOT PORTED there: each chunk load is recorded in `WorldLoad::chunk_loads` and reported.
//! Every other member `init` reaches does nothing, answers false / 0 / "" / null, and is reported once as
//! `not ported: <member>`; that includes the Lua world events (their listeners expect a loaded world).
use std::collections::HashMap;
use std::path::Path;

use super::client_boot::MenuSession;
use crate::java_nio::{read_string, ByteBuffer};
use crate::zombie::characters::iso_player::{player_db, PlayerData};
use crate::zombie::core::math::pz_math::fastfloor;
use crate::zombie::game_states::game_loading_state::GameLoadingHost;
use crate::zombie::game_time::{CorePoisonous, GameTime};
use crate::zombie::iso::cell_loader;
use crate::zombie::iso::iso_cell::IsoCell;
use crate::zombie::iso::iso_chunk::IsoChunk;
use crate::zombie::iso::iso_chunk_map::ChunkStatics;
use crate::zombie::iso::iso_meta_grid::{AlarmSettings, IsoMetaGrid};
use crate::zombie::iso::map_animals::MapAnimals;
use crate::zombie::iso::map_meta::{MapMeta, MetaSide};
use crate::zombie::iso::map_zone::MapZone;
use crate::zombie::iso::weather::climate_manager::ClimateManager;
use crate::zombie::iso::world_init::{IsoWorldInit, WorldInitHost};
use crate::zombie::iso::world_streamer::{ChunkLoadHost, WorldStreamer};
use crate::zombie::iso::worldgen::world_gen_params::{LoadResult, WorldGenParams};
use crate::zombie::savefile::player_db_helper;

/// Where the window client goes when the loading screen is clicked through: the save the load read and the player's
/// position `LoadPlayerForInfo` read from it. The IngameState is not made; the client's own world scene takes over.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldStart {
    pub save_dir: std::path::PathBuf,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// What the world load built, kept on the session.
pub struct WorldLoad {
    /// zombie.core.Core.initialWidth / initialHeight (statics, 1280.0 / 720.0 until GameLoadingState.enter's
    /// `Core.setInitialSize` copies Core.width / height into them)
    pub core_initial_size: (f32, f32),
    /// IsoWorld's fields and statics `init` wrote
    pub world: IsoWorldInit,
    /// IsoWorld.metaGrid after CreateStep1/CreateStep2
    pub meta_grid: Option<IsoMetaGrid>,
    /// WorldGenParams.INSTANCE after its load
    pub world_gen: WorldGenParams,
    /// GameTime.instance and ClimateManager after `GameTime.load` (None: no `map_t.bin`)
    pub game_time: Option<(GameTime, ClimateManager)>,
    /// What `IsoMetaGrid.load` read from `map_meta.bin` besides the grid's rooms and buildings (None: no file)
    pub map_meta: Option<MapMeta>,
    /// What `IsoMetaGrid.load("map_zone.bin", loadZone)` read (None: no file)
    pub map_zone: Option<MapZone>,
    /// What `IsoMetaGrid.load("map_animals.bin", loadAnimalZones)` read (None: no file)
    pub map_animals: Option<MapAnimals>,
    /// The player `LoadPlayerForInfo` read: `players.db`'s row (no data), or None
    pub player: Option<PlayerData>,
    /// IsoChunkMap's statics `init` and `LoadPlayerForInfo` write (`worldXa`, `worldYa`, `worldZa`, `mpWorldXa`, ...)
    pub chunk_map: HashMap<String, i32>,
    /// IsoChunkMap.SWorldX[0] / SWorldY[0] after `LoadPlayerForInfo`
    pub s_world: Option<(i32, i32)>,
    /// The exceptions the original logs and goes on (`ExceptionLogger.logException`)
    pub logged: Vec<String>,
    /// The statics of the chunk load (IsoChunkMap's, IsoChunk's, WorldStreamer.instance) and the chunks it made;
    /// `chunkGridWidth` from GameLoadingState's `IsoChunkMap.CalcChunkWidth`
    pub chunks: ChunkStatics,
    /// IsoWorld.currentCell after `CellLoader.LoadCellBinaryChunk`
    pub cell: Option<IsoCell>,
    /// Each `IsoChunk.LoadChunk` the World Streamer ran, in order: wx, wy, and whether the save has the chunk's
    /// `map/<wx>/<wy>.bin` (else the original makes it brand new from the map)
    pub chunk_loads: Vec<(i32, i32, bool)>,
}

impl Default for WorldLoad {
    fn default() -> Self {
        WorldLoad {
            core_initial_size: (1280.0, 720.0),
            world: Default::default(),
            meta_grid: None,
            world_gen: Default::default(),
            game_time: None,
            map_meta: None,
            map_zone: None,
            map_animals: None,
            player: None,
            chunk_map: HashMap::new(),
            s_world: None,
            logged: Vec::new(),
            chunks: Default::default(),
            cell: None,
            chunk_loads: Vec::new(),
        }
    }
}

/// The chunk load's calls out, for the session: what is not ported is collected for `not_ported`.
struct ChunkHost<'a> {
    save_dir: std::path::PathBuf,
    loads: &'a mut Vec<(i32, i32, bool)>,
    not_ported: Vec<&'static str>,
    log: Vec<String>,
}

impl ChunkHost<'_> {
    fn not_ported(&mut self, m: &'static str) {
        if !self.not_ported.contains(&m) {
            self.not_ported.push(m);
        }
    }
}

impl ChunkLoadHost for ChunkHost<'_> {
    fn load_chunk(&mut self, _chunk: &mut IsoChunk, wx: i32, wy: i32) -> bool {
        let disk = self
            .save_dir
            .join("map")
            .join(wx.to_string())
            .join(format!("{wy}.bin"))
            .exists();
        self.loads.push((wx, wy, disk));
        // the squares stay empty: the chunk is taken as loaded, as the original's LoadChunk answers for a good file
        self.not_ported("iso.IsoChunk.LoadChunk");
        true
    }
    fn vehicles_load_chunk(&mut self, _chunk: &mut IsoChunk) {
        self.not_ported("vehicles.VehiclesDB2.loadChunk");
    }
    fn load_in_world_streamer_thread(&mut self, _chunk: &mut IsoChunk) {
        self.not_ported("iso.IsoChunk.loadInWorldStreamerThread");
    }
    fn do_load_gridsquare(&mut self, _chunk: &mut IsoChunk) {
        self.not_ported("iso.IsoChunk.doLoadGridsquare");
    }
    fn set_cache(&mut self, _chunk: &mut IsoChunk) {
        self.not_ported("iso.IsoChunk.setCache");
    }
    fn update_buildings(&mut self, _chunk: &mut IsoChunk) {
        self.not_ported("iso.IsoChunk.updateBuildings");
    }
    fn debug_log(&mut self, line: &str) {
        self.log.push(line.to_string());
    }
    fn on_post_map_load(&mut self, _wx: i32, _wy: i32) {
        self.not_ported("Lua.LuaEventManager.triggerEvent(OnPostMapLoad)");
    }
}

struct Session<'a> {
    s: &'a mut MenuSession,
    load: &'a mut WorldLoad,
}

fn base(label: &str) -> &str {
    label.split('(').next().unwrap_or(label)
}

impl Session<'_> {
    fn media(&self) -> std::path::PathBuf {
        self.s.lm.loader.borrow().game_root().join("media")
    }
    fn read_save_file(&self, name: &str) -> Option<Vec<u8>> {
        crate::vfs::read(&GameLoadingHost::file_in_current_save(self.s, name)).ok()
    }
    fn game_map(&self) -> String {
        self.s.lm.statics.state.game.borrow().game_map.clone()
    }

    /// SandboxOptions.instance (made on first use, as the Lua sees it).
    fn sandbox(
        &mut self,
    ) -> Result<std::rc::Rc<super::exposed_methods::SandboxOptionsObject>, String> {
        let lm = &mut self.s.lm;
        super::exposed_methods::sandbox_options_instance(&lm.statics, &mut lm.thread)
            .map_err(|e| format!("{e:?}"))
    }

    /// zombie.SandboxOptions.load(): `map_sand.bin` into SandboxOptions.instance, then handleOldZombiesFile1,
    /// applySettings and toLua; no file, or an exception (logged), resets it to the defaults and runs updateFromLua.
    fn sandbox_load(&mut self) -> Result<(), String> {
        let o = self.sandbox()?;
        if let Some(data) = self.read_save_file("map_sand.bin") {
            let r = o.0.borrow_mut().load(&data);
            match r {
                Ok(()) => {
                    let log = std::mem::take(&mut o.0.borrow_mut().log);
                    self.load.logged.extend(log);
                    if Path::new(&GameLoadingHost::file_in_current_save(
                        self.s,
                        "zombies.ini",
                    ))
                    .exists()
                    {
                        self.s.not_ported("SandboxOptions.handleOldZombiesFile1");
                    }
                    // GameTime.instance's start date, day length and start time of day
                    self.s.not_ported("SandboxOptions.applySettings");
                    return self.sandbox_to_lua(&o);
                }
                Err(e) => self.load.logged.push(e),
            }
        }
        o.0.borrow_mut().reset_to_default();
        // reads SandboxVars back and sets GameTime.multiplierBias
        self.s.not_ported("SandboxOptions.updateFromLua");
        Ok(())
    }

    /// zombie.SandboxOptions.toLua: every option writes its value to the Lua global `SandboxVars`.
    fn sandbox_to_lua(
        &mut self,
        o: &super::exposed_methods::SandboxOptionsObject,
    ) -> Result<(), String> {
        use crate::se::krka::kahlua::j2se::kahlua_table_impl::KahluaTableImpl;
        use crate::se::krka::kahlua::vm::object::Object;
        let env = self.s.lm.statics.env().map_err(|e| format!("{e:?}"))?;
        let vars = match KahluaTableImpl::rawget(&env, &Object::str("SandboxVars"))
            .map_err(|e| format!("{e:?}"))?
        {
            Object::Table(t) => t,
            _ => return Err("java.lang.NullPointerException: SandboxVars".into()),
        };
        let o = o.0.borrow();
        (0..o.get_num_options())
            .try_for_each(|i| o.to_table(i, &vars))
            .map_err(|e| format!("{e:?}"))
    }

    /// The meta grid's sandbox inputs from SandboxOptions.instance: `alarm`, `alarmDecay`, and `doesPowerGridExist()`
    /// (`IsoWorld.getWorldAgeDays()`, GameTime's world age in days as a float, at most `elecShutModifier`).
    fn alarm_settings(&mut self) -> Result<AlarmSettings, String> {
        let o = self.sandbox()?;
        let o = o.0.borrow();
        let int = |name: &str| {
            o.get_int(name)
                .ok_or_else(|| format!("no sandbox option {name}"))
        };
        let gt = self.load.game_time.as_ref().map(|(g, _)| g);
        let hours = gt.map_or_else(
            || GameTime::default().get_world_age_hours(),
            |g| g.get_world_age_hours(),
        );
        // GameTime.getWorldAgeDaysSinceBegin: hours / 24 + (timeSinceApo - 1) * 30
        let days = (hours / 24.0 + f64::from((int("TimeSinceApo")? - 1) * 30)) as f32;
        Ok(AlarmSettings {
            last_stand: GameLoadingHost::game_mode(self.s) == "LastStand",
            power_grid_exists: days <= int("ElecShutModifier")? as f32,
            alarm: int("Alarm")?,
            alarm_decay: int("AlarmDecay")?,
        })
    }

    /// zombie.basements.Basements.beforeLoadMetaGrid for a saved world: the placements and basement buildings of
    /// `map_basements.bin` merged into the meta grid (they are part of the ids `map_meta.bin` names). A new world
    /// (no file: placements from the seed, then `writeSavefile`) is not ported here.
    fn basements_before_load(&mut self) -> Result<(), String> {
        let Some(saved) = self.read_save_file("map_basements.bin") else {
            self.s
                .not_ported("basements.Basements.beforeLoadMetaGrid (a new world)");
            return Ok(());
        };
        let media = self.media();
        let dirs = IsoMetaGrid::lot_directories(&media, &self.game_map());
        let Some(g) = self.load.meta_grid.as_mut() else {
            return Err("java.lang.NullPointerException: Basements before CreateStep1".into());
        };
        let b = crate::zombie::basements::Basements::before_load_meta_grid_from_save(
            &media, g, &dirs, &saved,
        )?;
        self.load.logged.extend(b.log);
        Ok(())
    }

    /// zombie.iso.IsoMetaGrid.load(String, BiConsumer): `map_zone.bin` through `loadZone` or `map_animals.bin` through
    /// `loadAnimalZones`, with world version -1 (read from the file); no file is nothing, an exception is logged.
    fn zones_load(&mut self, animals: bool) -> Result<(), String> {
        let name = if animals {
            "map_animals.bin"
        } else {
            "map_zone.bin"
        };
        let Some(data) = self.read_save_file(name) else {
            return Ok(());
        };
        let Some(g) = self.load.meta_grid.as_mut() else {
            return Err(format!(
                "java.lang.NullPointerException: {name} before CreateStep1"
            ));
        };
        let mut b = ByteBuffer::wrap_slice_buffer(&data);
        if animals {
            match g.load_animal_zones(&mut b, -1) {
                Ok(m) => {
                    self.load.logged.extend(m.log.iter().cloned());
                    self.load.map_animals = Some(m);
                }
                Err(e) => self.load.logged.push(e),
            }
        } else {
            match g.load_zone(&mut b, -1) {
                Ok(m) => {
                    self.load.logged.extend(m.log.iter().cloned());
                    self.load.map_zone = Some(m);
                }
                Err(e) => self.load.logged.push(e),
            }
        }
        Ok(())
    }

    /// zombie.iso.IsoMetaGrid.loadCells("metagrid", "metacell_(-?[0-9]+)_(-?[0-9]+)\.bin", IsoMetaCell::load): the
    /// save's `metagrid` folder (files in name order, see `load_metacells`).
    fn metacells_load(&mut self) -> Result<(), String> {
        let dir = GameLoadingHost::current_save_dir(self.s);
        let Some(g) = self.load.meta_grid.as_mut() else {
            return Err("java.lang.NullPointerException: loadCells before CreateStep1".into());
        };
        let log = g.load_metacells(Path::new(&dir));
        self.load.logged.extend(log);
        Ok(())
    }

    /// zombie.iso.IsoMetaGrid.load(): `map_meta.bin` into the meta grid; no file is nothing, an exception is logged.
    /// The `compact()` of the cells' id maps has no counterpart here.
    fn meta_grid_load(&mut self) -> Result<(), String> {
        let Some(data) = self.read_save_file("map_meta.bin") else {
            return Ok(());
        };
        let Some(g) = self.load.meta_grid.as_mut() else {
            return Err(
                "java.lang.NullPointerException: IsoMetaGrid.load before CreateStep1".into(),
            );
        };
        match g.load(
            &mut ByteBuffer::wrap_slice_buffer(&data),
            MetaSide::SinglePlayer,
        ) {
            Ok(m) => {
                self.load.logged.extend(m.log.iter().cloned());
                self.load.map_meta = Some(m);
            }
            Err(e) => self.load.logged.push(e),
        }
        Ok(())
    }

    /// zombie.iso.IsoWorld.LoadPlayerForInfo (single player): `map_p.bin` when it exists ("PLYR" and the server
    /// player id optional, the id string, then worldX, worldY and IsoChunkMap.worldXa/Ya/Za); otherwise
    /// PlayerDB.importPlayersFromVehiclesDB and `loadLocalPlayerInfo(1)`. `IsoWorld.saveoffsetx/y` are 0.
    fn load_player_for_info(&mut self) -> Result<bool, String> {
        if let Some(data) = self.read_save_file("map_p.bin") {
            let mut b = ByteBuffer::wrap_slice_buffer(&data);
            if b.get_bytes(4)? == b"PLYR" {
                b.get_int()?;
            } else {
                b.set_position(0)?;
            }
            read_string(&mut b)?;
            let world = (b.get_int()?, b.get_int()?);
            for name in ["worldXa", "worldYa", "worldZa"] {
                let v = b.get_int()?;
                self.load.chunk_map.insert(name.into(), v);
            }
            self.load.s_world = Some(world);
            return Ok(true);
        }
        let dir = GameLoadingHost::current_save_dir(self.s);
        // VehiclesDB2.importPlayersFromOldDB: only a vehicles.db of the old format has a `localPlayers` table
        let vehicles = Path::new(&dir).join("vehicles.db");
        if vehicles.exists() && player_db::load_local_players(&vehicles).is_ok() {
            self.s
                .not_ported("savefile.PlayerDB.importPlayersFromVehiclesDB");
        }
        self.load_local_player_info(&Path::new(&dir).join("players.db"), 1)
    }

    /// zombie.savefile.PlayerDB.loadLocalPlayerInfo: the row without its data; worldXa/Ya/Za are the floored
    /// position, SWorldX/Y[0] its chunk (8 squares). A failed read is logged and gives false.
    fn load_local_player_info(&mut self, db: &Path, sql_id: i32) -> Result<bool, String> {
        let p = match player_db::load_everything_except_bytes(db, sql_id) {
            Ok(Some(p)) => p,
            Ok(None) => return Ok(false),
            Err(e) => {
                self.load.logged.push(e);
                return Ok(false);
            }
        };
        for (name, v) in [("worldXa", p.x), ("worldYa", p.y), ("worldZa", p.z)] {
            self.load.chunk_map.insert(name.into(), fastfloor(v));
        }
        self.load.s_world = Some((fastfloor(p.x / 8.0), fastfloor(p.y / 8.0)));
        self.load.player = Some(p);
        Ok(true)
    }

    /// IsoMetaGrid.CreateStep1: the map folders of `Core.gameMap`, then (the loader threads) every cell's lot header.
    fn create_step1(&mut self) -> Result<(), String> {
        let media = self.media();
        let dirs = IsoMetaGrid::lot_directories(&media, &self.game_map());
        let p = &self.load.world_gen;
        let mut g = IsoMetaGrid::default();
        g.create_step1(
            &media,
            &dirs,
            (p.min_x_cell, p.min_y_cell, p.max_x_cell, p.max_y_cell),
        )?;
        // the world generator's Voronoi values are not wired here
        let s = &mut *self.s;
        for e in g.load_all_cells(&mut |n| GameLoadingHost::rand_next(s, n), &mut |_, _| {
            Vec::new()
        }) {
            self.load.logged.push(e);
        }
        self.load.meta_grid = Some(g);
        Ok(())
    }

    fn create_step2(&mut self) -> Result<(), String> {
        let Some(mut g) = self.load.meta_grid.take() else {
            return Err(
                "java.lang.NullPointerException: IsoMetaGrid.CreateStep2 before CreateStep1".into(),
            );
        };
        let alarm = self.alarm_settings()?;
        let rand = std::cell::RefCell::new(&mut *self.s);
        g.create_step2(
            &alarm,
            &mut |n| GameLoadingHost::rand_next(*rand.borrow_mut(), n),
            &mut |a, b| a + GameLoadingHost::rand_next(*rand.borrow_mut(), b - a),
        );
        self.load.meta_grid = Some(g);
        Ok(())
    }

    /// GameTime.load(): `map_t.bin` into a new GameTime and ClimateManager; a broken file is logged.
    fn game_time_load(&mut self) {
        let Some(data) = self.read_save_file("map_t.bin") else {
            return;
        };
        let mut gt = GameTime::default();
        let mut cm = ClimateManager::default();
        let mut core = CorePoisonous::default();
        let mut log = Vec::new();
        let r = gt.load(
            &data,
            self.load.world.saved_world_version,
            MetaSide::SinglePlayer,
            &mut core,
            &mut cm,
            &mut log,
        );
        self.load.logged.extend(log);
        if let Err(e) = r {
            self.load.logged.push(e);
        }
        self.load.game_time = Some((gt, cm));
    }
}

impl Session<'_> {
    fn chunk_host(&mut self) -> ChunkHost<'_> {
        ChunkHost {
            save_dir: GameLoadingHost::current_save_dir(self.s).into(),
            loads: &mut self.load.chunk_loads,
            not_ported: Vec::new(),
            log: Vec::new(),
        }
    }
    fn chunk_host_done(&mut self, not_ported: Vec<&'static str>, log: Vec<String>) {
        for m in not_ported {
            self.s.not_ported(m);
        }
        for line in log {
            GameLoadingHost::debug_general(self.s, &line);
        }
    }

    /// zombie.iso.CellLoader.LoadCellBinaryChunk(IsoSpriteManager, int, int) on a single-player load: IsoChunkMap's
    /// worldXa/worldYa are what init wrote.
    fn load_cell_binary_chunk(&mut self, label: &str) -> Result<bool, String> {
        let args = label
            .find('(')
            .map_or("", |i| &label[i + 1..label.len() - 1]);
        let n: Vec<i32> = args
            .split(", ")
            .skip(1)
            .filter_map(|a| a.parse().ok())
            .collect();
        let [wx, wy] = n[..] else {
            return Err(format!("LoadCellBinaryChunk: {label}"));
        };
        let mut st = std::mem::take(&mut self.load.chunks);
        st.world_xa = self
            .load
            .chunk_map
            .get("worldXa")
            .copied()
            .unwrap_or(st.world_xa);
        st.world_ya = self
            .load
            .chunk_map
            .get("worldYa")
            .copied()
            .unwrap_or(st.world_ya);
        let grid = self.load.meta_grid.take();
        let mut h = self.chunk_host();
        let r = cell_loader::load_cell_binary_chunk_cell(
            &mut st,
            &mut h,
            |x, y| grid.as_ref().is_some_and(|g| g.is_valid_chunk(x, y)),
            false,
            false,
            wx,
            wy,
        );
        let (np, log) = (
            std::mem::take(&mut h.not_ported),
            std::mem::take(&mut h.log),
        );
        self.load.meta_grid = grid;
        self.load.chunks = st;
        self.chunk_host_done(np, log);
        self.load.cell = Some(r?);
        Ok(true)
    }

    /// The World Streamer thread, run until it has no job (the main thread's `isBusy` loop then ends).
    fn world_streamer_run(&mut self) -> Result<(), String> {
        let mut st = std::mem::take(&mut self.load.chunks);
        let mut h = self.chunk_host();
        let mut r = Ok(());
        while r.is_ok() && st.streamer.is_busy() {
            // IsoPlayer.players: none yet
            r = WorldStreamer::thread_loop(&mut st, &[None; 4], &mut h);
        }
        let (np, log) = (
            std::mem::take(&mut h.not_ported),
            std::mem::take(&mut h.log),
        );
        self.load.chunks = st;
        self.chunk_host_done(np, log);
        r
    }

    /// IsoWorld.init: `IsoChunk.loadGridSquare.copyTo(loaded)`, then `currentCell.chunkMap[0].setChunkDirect(chunk,
    /// false)` for each.
    fn take_loaded_chunks(&mut self) {
        let mut st = std::mem::take(&mut self.load.chunks);
        let loaded: Vec<usize> = st.load_grid_square.iter().copied().collect();
        let mut cell = self.load.cell.take();
        let mut h = self.chunk_host();
        if let Some(cell) = cell.as_mut() {
            for c in loaded {
                cell.chunk_map[0].set_chunk_direct(&mut st, &mut h, c);
            }
        }
        let (np, log) = (
            std::mem::take(&mut h.not_ported),
            std::mem::take(&mut h.log),
        );
        self.load.cell = cell;
        self.load.chunks = st;
        self.chunk_host_done(np, log);
    }
}

impl WorldInitHost for Session<'_> {
    fn call(&mut self, label: &str) -> Result<(), String> {
        if let Some(text) = label.strip_prefix("debug.DebugType.println(") {
            GameLoadingHost::debug_general(self.s, text.strip_suffix(')').unwrap_or(text));
            return Ok(());
        }
        if let Some(map) = label.strip_prefix("core.Core.gameMap=") {
            self.s.lm.statics.state.game.borrow_mut().game_map = map.to_string();
            return Ok(());
        }
        match label {
            "iso.IsoMetaGrid.CreateStep1" => return self.create_step1(),
            "iso.IsoMetaGrid.CreateStep2" => return self.create_step2(),
            "SandboxOptions.load" => return self.sandbox_load(),
            "iso.IsoMetaGrid.load" => return self.meta_grid_load(),
            "basements.Basements.beforeLoadMetaGrid" => return self.basements_before_load(),
            "iso.IsoMetaGrid.load(map_zone.bin, _)" => return self.zones_load(false),
            "iso.IsoMetaGrid.load(map_animals.bin, _)" => return self.zones_load(true),
            "GameTime.load" => {
                self.game_time_load();
                return Ok(());
            }
            "util.CappedConcurrentQueue.copyTo(_)" => {
                self.take_loaded_chunks();
                return Ok(());
            }
            "core.logger.ExceptionLogger.logException(_)" => {
                self.load
                    .logged
                    .push("an exception IsoWorld.init caught".into());
                return Ok(());
            }
            _ => {}
        }
        if label.starts_with("iso.IsoMetaGrid.loadCells(metagrid, ") {
            return self.metacells_load();
        }
        if let Some((name, v)) = label
            .strip_prefix("iso.IsoChunkMap.")
            .and_then(|l| l.split_once('='))
        {
            if let Ok(v) = v.parse() {
                self.load.chunk_map.insert(name.to_string(), v);
                return Ok(());
            }
        }
        // writes, constructors and the rest: not ported (statics the port keeps elsewhere are not written back)
        let member = if label.starts_with("new ") {
            label
        } else {
            base(label).split('=').next().unwrap_or(label)
        };
        self.s.not_ported(member);
        Ok(())
    }
    fn flag(&mut self, label: &str) -> Result<bool, String> {
        Ok(match base(label) {
            "network.GameClient.client" | "network.GameServer.server" => false,
            "core.Core.tutorial" => GameLoadingHost::tutorial(self.s),
            "core.Core.debug" => GameLoadingHost::debug(self.s),
            // set by WorldConverter.convert, which is not ported
            "gameStates.GameLoadingState.worldVersionError" => false,
            "savefile.PlayerDBHelper.isPlayerAlive" => {
                player_db_helper::is_player_alive(&GameLoadingHost::current_save_dir(self.s), 1)
            }
            // the streamer's jobs all run before the main thread looks (it sleeps while the thread works)
            "iso.WorldStreamer.isBusy" => {
                self.world_streamer_run()?;
                false
            }
            // what the original answers here (no weather effects object yet)
            "iso.IsoCell.initWeatherFx" => false,
            "iso.IsoWorld.LoadPlayerForInfo" => self.load_player_for_info()?,
            m => {
                self.s.not_ported(m);
                false
            }
        })
    }
    fn int(&mut self, label: &str) -> Result<i32, String> {
        if let Some(name) = label.strip_prefix("iso.IsoChunkMap.") {
            return Ok(self.load.chunk_map.get(name).copied().unwrap_or(0));
        }
        match base(label) {
            // IsoPlayer.assumedPlayer: no player made yet, so 0
            "characters.IsoPlayer.getPlayerIndex" => Ok(0),
            m => {
                self.s.not_ported(m);
                Ok(0)
            }
        }
    }
    fn float(&mut self, label: &str) -> Result<f32, String> {
        self.s.not_ported(base(label));
        Ok(0.0)
    }
    fn string(&mut self, label: &str) -> Result<Option<String>, String> {
        let arg = label.find('(').map(|i| &label[i + 1..label.len() - 1]);
        Ok(Some(match base(label) {
            "ZomboidFileSystem.getCurrentSaveDir" => GameLoadingHost::current_save_dir(self.s),
            "ZomboidFileSystem.getMediaPath" => self
                .media()
                .join(arg.unwrap_or_default())
                .to_string_lossy()
                .into_owned(),
            "core.Translator.getText" => {
                let key = arg.and_then(|a| a.split(", ").next()).unwrap_or_default();
                GameLoadingHost::get_text(self.s, key, &[])
            }
            "core.Core.gameSaveWorld" => GameLoadingHost::game_save_world(self.s),
            "ServerOptions.seed.getValue" | "ServerOptions.spawnPoint.getValue" => String::new(),
            m => {
                self.s.not_ported(m);
                String::new()
            }
        }))
    }
    fn object(&mut self, label: &str) -> Result<bool, String> {
        match base(label) {
            // no Lua debug scenario
            "se.krka.kahlua.vm.KahluaTable.rawget" => {}
            "iso.CellLoader.LoadCellBinaryChunk" => return self.load_cell_binary_chunk(label),
            m => self.s.not_ported(m),
        }
        Ok(false)
    }
    fn list(&mut self, label: &str) -> Result<(), String> {
        self.s.not_ported(base(label));
        Ok(())
    }
    fn ordinal(&mut self, label: &str, _names: &[&str]) -> Result<usize, String> {
        if base(label) != "iso.worldgen.WorldGenParams.load" {
            self.s.not_ported(base(label));
            return Ok(0);
        }
        let data = self.read_save_file("map_worldgen.bin");
        let (result, error) = self.load.world_gen.load_file(data.as_deref());
        if let Some(e) = error {
            self.load.logged.push(e);
        }
        Ok(match result {
            LoadResult::NotPresent => 1,
            LoadResult::Done => 2,
        })
    }
    fn present(&mut self, label: &str) -> bool {
        // IsoWorld's meta grid and the sprite manager always exist in the original
        matches!(
            label,
            "iso.IsoWorld.metaGrid" | "iso.sprite.IsoSpriteManager.instance"
        )
    }
    fn file_in_current_save(&mut self, name: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.read_save_file(name))
    }
    fn file_exists(&mut self, path: &str) -> bool {
        Path::new(path).exists()
    }
    fn current_time_millis(&mut self) -> i64 {
        GameLoadingHost::current_time_millis(self.s)
    }
    fn sleep(&mut self, _millis: i64) {}
    fn loaded_player_chunk(&mut self) -> Option<(i32, i32)> {
        self.load.s_world
    }
}

/// GameLoadingState's `IsoWorld.instance.init()` on the session.
pub(super) fn iso_world_init(s: &mut MenuSession) -> Result<(), String> {
    let mut load = std::mem::take(&mut s.world_load);
    let mut world = std::mem::take(&mut load.world);
    let r = world.init(&mut Session { s, load: &mut load });
    load.world = world;
    s.world_load = load;
    r
}
