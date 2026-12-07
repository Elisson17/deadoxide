//! The MenuSession as the host of `IsoWorld.init` (single player), for the loading thread's `iso_world_init`.
//! Real: the save's files (`map_ver.bin` → `Core.gameMap`, the world version, `map_worldgen.bin` through
//! `WorldGenParams.load`, `map_t.bin` through `GameTime.load`), the meta grid of the save's map (`IsoMetaGrid.CreateStep1`
//! with every cell's lot header, `CreateStep2`), `PlayerDBHelper.isPlayerAlive`, translations, media paths, the clock.
//! Every other member `init` reaches does nothing, answers false / 0 / "" / null, and is reported once as
//! `not ported: <member>`; that includes the Lua world events (their listeners expect a loaded world) and
//! `LoadPlayerForInfo`, so a save with a live player stops the load there, as a failed player read does in the original.
use std::path::Path;

use super::client_boot::MenuSession;
use crate::zombie::game_states::game_loading_state::GameLoadingHost;
use crate::zombie::game_time::{CorePoisonous, GameTime};
use crate::zombie::iso::iso_meta_grid::{AlarmSettings, IsoMetaGrid};
use crate::zombie::iso::map_meta::MetaSide;
use crate::zombie::iso::weather::climate_manager::ClimateManager;
use crate::zombie::iso::world_init::{IsoWorldInit, WorldInitHost};
use crate::zombie::iso::worldgen::world_gen_params::{LoadResult, WorldGenParams};
use crate::zombie::savefile::player_db_helper;

/// What the world load built, kept on the session.
#[derive(Default)]
pub struct WorldLoad {
    /// IsoWorld's fields and statics `init` wrote
    pub world: IsoWorldInit,
    /// IsoWorld.metaGrid after CreateStep1/CreateStep2
    pub meta_grid: Option<IsoMetaGrid>,
    /// WorldGenParams.INSTANCE after its load
    pub world_gen: WorldGenParams,
    /// GameTime.instance and ClimateManager after `GameTime.load` (None: no `map_t.bin`)
    pub game_time: Option<(GameTime, ClimateManager)>,
    /// The exceptions the original logs and goes on (`ExceptionLogger.logException`)
    pub logged: Vec<String>,
}

/// SandboxOptions' defaults the meta grid reads: `alarm` (`newEnumOption("Alarm", 6, 4)`), `alarmDecay`
/// (`newEnumOption("AlarmDecay", 6, 2)`), and a power grid. PLACEHOLDER until `SandboxOptions.load` (`map_sand.bin`)
/// is ported: a save's own sandbox settings are not read.
fn default_alarm(game_mode: &str) -> AlarmSettings {
    AlarmSettings {
        last_stand: game_mode == "LastStand",
        power_grid_exists: true,
        alarm: 4,
        alarm_decay: 2,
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
        let alarm = default_alarm(&GameLoadingHost::game_mode(self.s));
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
            "GameTime.load" => {
                self.game_time_load();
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
            // reads the original answers false for here (single player, no Lua debug scenario, an idle streamer)
            "iso.WorldStreamer.isBusy" | "iso.IsoCell.initWeatherFx" => false,
            m => {
                self.s.not_ported(m);
                false
            }
        })
    }
    fn int(&mut self, label: &str) -> Result<i32, String> {
        self.s.not_ported(base(label));
        Ok(0)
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
            // no Lua debug scenario, and the cell is not loaded
            "se.krka.kahlua.vm.KahluaTable.rawget" => {}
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
