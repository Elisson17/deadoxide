//! zombie.gameStates.GameLoadingState: the world load between the menu (or the login queue) and the IngameState.
//! `enter` prepares the save and starts the loading thread, `update` releases the thread's two asset waits and answers
//! Continue once it is done and the player clicks, `exit` fades out and sets up the player's UI. Everything outside the
//! state's own fields is the host's `GameLoadingHost`. Java's statics (the state's and ScreenFader's) are fields here.
//!
//! Not ported: the loading thread (`GameLoadingState$1`; the host's `start_loader`), `render`, IngameState
//! (`redirect_state` answers which state to make), the two asset locks' `notifyAll` (the thread's side) and the Lua
//! thread's `debugOwnerThread` writes (the port has no debug owner).
use std::path::{Path, PathBuf};

use crate::zombie::game_states::game_state_machine::StateAction;
use crate::zombie::game_states::terms_of_service_state::Frame;
use crate::zombie::ui::screen_fader::ScreenFader;

/// What GameLoadingState reads and calls outside its own fields. Each method is the Java member it names.
pub trait GameLoadingHost: Frame {
    // GameClient, ServerOptions
    /// GameClient.client
    fn client(&self) -> bool;
    /// GameClient.instance.connected
    fn connected(&self) -> bool;
    /// GameClient.instance.init()
    fn client_init(&mut self);
    /// GameClient.instance.id
    fn client_id(&self) -> i32;
    /// GameClient.instance.update()
    fn client_update(&mut self);
    /// GameClient.instance.sendLoginQueueDone
    fn send_login_queue_done(&mut self, millis: i64);
    /// GameClient.instance.Shutdown()
    fn client_shutdown(&mut self);
    /// GameClient.username
    fn username(&self) -> String;
    /// NetworkAIParams.Init()
    fn network_ai_params_init(&mut self);
    /// ServerOptions.getInstance().udpPort.getValue()
    fn udp_port(&self) -> i32;
    /// ServerOptions.instance.safehouseAllowTrepass.getValue()
    fn safehouse_allow_trepass(&self) -> bool;
    /// ServerBrowser.setSuppressLuaCallbacks
    fn set_suppress_lua_callbacks(&mut self, suppress: bool);
    /// SteamUtils.shutdown()
    fn steam_shutdown(&mut self);

    // GameWindow
    /// GameWindow.loadedAsClient =
    fn set_loaded_as_client(&mut self, loaded: bool);
    /// GameWindow.okToSaveOnExit =
    fn set_ok_to_save_on_exit(&mut self, ok: bool);
    /// GameWindow.serverDisconnected
    fn server_disconnected(&self) -> bool;
    fn set_server_disconnected(&mut self, disconnected: bool);
    /// GameWindow.DoLoadingText
    fn do_loading_text(&mut self, text: &str);
    /// GameWindow.fileSystem.hasWork()
    fn file_system_has_work(&self) -> bool;
    /// GameWindow.activatedJoyPad != null && it isAPressed()
    fn joypad_a_pressed(&self) -> bool;

    // Core
    /// Core.gameSaveWorld
    fn game_save_world(&self) -> String;
    fn set_game_save_world(&mut self, name: &str);
    /// Core.gameMode / Core.getInstance().getGameMode()
    fn game_mode(&self) -> String;
    /// Core.getInstance().setGameMode
    fn set_game_mode(&mut self, mode: &str);
    /// Core.tutorial
    fn tutorial(&self) -> bool;
    /// Core.isLastStand()
    fn last_stand(&self) -> bool;
    /// Core.debug
    fn debug(&self) -> bool;
    /// Core.getInstance().isNoSave()
    fn no_save(&self) -> bool;
    /// Core.getInstance().initFBOs()
    fn init_fbos(&mut self);
    /// Core.getInstance().initShaders()
    fn init_shaders(&mut self);
    /// Core.setInitialSize()
    fn set_initial_size(&mut self);
    /// GameServer.server
    fn server(&self) -> bool;

    // files
    /// ZomboidFileSystem.getCurrentSaveDir()
    fn current_save_dir(&self) -> String;
    /// ZomboidFileSystem.getFileInCurrentSave
    fn file_in_current_save(&self, name: &str) -> PathBuf;
    /// ZomboidFileSystem.getFileNameInCurrentSave
    fn file_name_in_current_save(&self, name: &str) -> String;
    /// ZomboidFileSystem.getCacheDir()
    fn cache_dir(&self) -> String;
    /// SavefileNaming.ensureSubdirectoriesExist
    fn ensure_subdirectories_exist(&mut self, dir: &str);
    /// IsoWorld.instance.getWorld()
    fn world(&self) -> String;
    /// LuaManager.GlobalObject.deleteSave
    fn delete_save(&mut self, name: &str);
    /// LuaManager.GlobalObject.createWorld
    fn create_world(&mut self, name: &str);

    // text
    /// Translator.getText
    fn get_text(&self, key: &str, args: &[i32]) -> String;
    /// `Translator.getUI().keySet()` in the Java map's iteration order
    fn ui_keys(&self) -> Vec<String>;
    /// TextManager.instance.MeasureStringX(UIFont.<font>, text)
    fn measure_string_x(&self, font: &str, text: &str) -> i32;

    // log
    /// DebugLog.log
    fn log(&mut self, message: &str);
    /// DebugType.DetailedInfo.println
    fn detailed_info(&mut self, message: &str);
    /// ExceptionLogger.logException
    fn log_exception(&mut self, error: &str);

    // world and assets
    /// WorldMapImages.Reset()
    fn world_map_images_reset(&mut self) -> Result<(), String>;
    /// WorldMapVisited.Reset()
    fn world_map_visited_reset(&mut self) -> Result<(), String>;
    /// LuaManager.releaseAllVideoTextures()
    fn release_all_video_textures(&mut self) -> Result<(), String>;
    /// ChunkMapFilenames.instance.clear()
    fn chunk_map_filenames_clear(&mut self);
    /// LuaManager.LoadDirBase
    fn load_dir_base(&mut self, dir: &str) -> Result<(), String>;
    /// LuaManager.finishChecksum()
    fn finish_checksum(&mut self) -> Result<(), String>;
    /// ScriptManager.instance.LoadedAfterLua()
    fn scripts_loaded_after_lua(&mut self);
    /// SkyBox.getInstance()
    fn sky_box_instance(&mut self);
    /// IsoPuddles.getInstance()
    fn iso_puddles_instance(&mut self);
    /// IsoWater.getInstance()
    fn iso_water_instance(&mut self);
    /// IsoChunkMap.CalcChunkWidth()
    fn calc_chunk_width(&mut self);
    /// IsoChunkMap.chunkGridWidth
    fn chunk_grid_width(&self) -> i32;
    /// LosUtil.init
    fn los_util_init(&mut self, width: i32, height: i32);
    /// WorldDictionary.setIsNewGame
    fn world_dictionary_set_is_new_game(&mut self, new_game: bool);
    /// OutfitManager.instance.isLoadingClothingItems()
    fn is_loading_clothing_items(&self) -> bool;
    /// OutfitManager.instance.debugOutfits()
    fn debug_outfits(&mut self);
    /// ModelManager.instance.isLoadingAnimations()
    fn is_loading_animations(&self) -> bool;
    /// exec() of every ScriptManager.instance.getAllRuntimeAnimationScripts()
    fn exec_runtime_animation_scripts(&mut self);
    /// WorldStreamer.instance.isBusy()
    fn world_streamer_busy(&self) -> bool;

    // input, sound, time, process
    /// Mouse.isButtonDown
    fn mouse_button_down(&self, button: i32) -> bool;
    /// GameKeyboard.isKeyDownRaw
    fn key_down_raw(&self, key: i32) -> bool;
    /// GameKeyboard.noEventsWhileLoading =
    fn set_no_events_while_loading(&mut self, no_events: bool);
    /// SoundManager.instance.Purge()
    fn sound_purge(&mut self);
    /// SoundManager.instance.setMusicState
    fn set_music_state(&mut self, state: &str);
    /// SoundManager.instance.stopMusic
    fn stop_music(&mut self, name: &str);
    /// SoundManager.instance.playUISound
    fn play_ui_sound(&mut self, name: &str);
    /// AmbientStreamManager.instance.init()
    fn ambient_stream_init(&mut self);
    /// System.currentTimeMillis()
    fn current_time_millis(&self) -> i64;
    /// Thread.sleep
    fn sleep(&mut self, millis: i64);
    /// System.exit (the real one does not return)
    fn system_exit(&mut self, code: i32);
    /// Starts the GameLoadingThread (`loader = new Thread(..); loader.start()`)
    fn start_loader(&mut self);
    /// `loader = null`
    fn clear_loader(&mut self);

    // Lua and UI
    /// LuaEventManager.RunQueuedEvents()
    fn run_queued_events(&mut self);
    /// LuaEventManager.triggerEvent(name)
    fn trigger_event(&mut self, name: &str);
    /// `LuaEventManager.triggerEvent("OnCreatePlayer", 0, IsoPlayer.players[0])`
    fn trigger_on_create_player(&mut self);
    /// LuaEventManager.Reset()
    fn lua_event_reset(&mut self);
    /// LuaManager.call(function, "")
    fn lua_call(&mut self, function: &str);
    /// UIManager.suspend =
    fn set_ui_suspend(&mut self, suspend: bool);
    /// UIManager.useUiFbo
    fn use_ui_fbo(&self) -> bool;
    fn set_use_ui_fbo(&mut self, use_ui_fbo: bool);
    /// UIManager.UI.clear()
    fn ui_clear(&mut self);
    /// UIManager.init()
    fn ui_init(&mut self);
    /// UIManager.setFadeBeforeUI
    fn set_fade_before_ui(&mut self, player: i32, fade: bool);
    /// UIManager.FadeOut
    fn fade_out(&mut self, player: i32, seconds: f64);
    /// UIManager.setFadeTime
    fn set_fade_time(&mut self, player: i32, time: f64);
    /// UIManager.getSpeedControls().SetCurrentGameSpeed
    fn set_current_game_speed(&mut self, speed: i32);
    /// ScreenFader.render: the host draws `fader.render(spriteRenderer, screenW, screenH)`
    fn render_fader(&mut self, fader: &ScreenFader);

    // player
    /// `IsoPlayer.setInstance(null); IsoPlayer.players[0] = null`
    fn clear_player(&mut self);
    /// IsoCamera.SetCharacterToFollow(IsoPlayer.getInstance())
    fn camera_follow_player(&mut self);
    /// The square of the safehouse the player's current square is in, `(getX, getY)` of
    /// `SafeHouse.isSafeHouse(square, username, true)`
    fn safehouse_of_player(&self, username: &str) -> Option<(i32, i32)>;
    /// IsoPlayer.getInstance().setX
    fn set_player_x(&mut self, x: f32);
    /// IsoPlayer.getInstance().setY
    fn set_player_y(&mut self, y: f32);
    /// `getIndex()` of IsoPlayer.getInstance() when it is not null and isAsleep()
    fn asleep_player_index(&self) -> Option<i32>;

    // mods and sandbox
    /// ActiveMods.getById("currentGame").checkMissingMods()
    fn check_missing_mods(&mut self);
    /// ActiveMods.getById("currentGame").checkMissingMaps()
    fn check_missing_maps(&mut self);
    /// ActiveMods.setLoadedMods(ActiveMods.getById("currentGame"))
    fn set_loaded_mods(&mut self);
    /// `new ActiveModsFile().write(path, ActiveMods.getById("currentGame"))`
    fn write_mods_file(&mut self, path: &str);
    /// `(getShortName(), asConfigOption().getValueAsString())` of every SandboxOptions option, by index
    fn sandbox_options(&self) -> Vec<(String, String)>;
}

/// The state redirectState makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameLoadingRedirect {
    /// `new IngameState()`
    Ingame,
}

/// zombie.gameStates.GameLoadingState's fields, statics included.
#[derive(Clone, Debug)]
pub struct GameLoadingState {
    pub new_game: bool,
    pub start_time: i64,
    pub world_version_error: bool,
    pub unexpected_error: bool,
    pub game_loading_string: String,
    pub player_wrong_ip: bool,
    pub showed_ui: bool,
    pub showed_click_to_skip: bool,
    pub player_created: bool,
    pub done: bool,
    pub converting_world: bool,
    pub converting_file_count: i32,
    pub converting_file_max: i32,
    pub wait_for_asset_loading_to_finish1: bool,
    pub wait_for_asset_loading_to_finish2: bool,
    pub time: f32,
    pub force_done: bool,
    /// the multiplayer port warning
    pub text: Option<String>,
    pub width: f32,
    pub screen_fader: ScreenFader,
    pub progress_fade_start_ms: i64,
    pub stage: i32,
    pub click_to_skip_alpha: f32,
    pub click_to_skip_fade_in: bool,
    pub quick_tips_list: Vec<String>,
    pub quick_tips_list_joke: Vec<String>,
}

impl Default for GameLoadingState {
    fn default() -> Self {
        GameLoadingState {
            new_game: true,
            start_time: 0,
            world_version_error: false,
            unexpected_error: false,
            game_loading_string: String::new(),
            player_wrong_ip: false,
            showed_ui: false,
            showed_click_to_skip: false,
            player_created: false,
            done: false,
            converting_world: false,
            converting_file_count: -1,
            converting_file_max: -1,
            wait_for_asset_loading_to_finish1: false,
            wait_for_asset_loading_to_finish2: false,
            time: 0.0,
            force_done: false,
            text: None,
            width: 0.0,
            screen_fader: ScreenFader::default(),
            progress_fade_start_ms: 0,
            stage: 0,
            click_to_skip_alpha: 1.0,
            click_to_skip_fade_in: false,
            quick_tips_list: Vec::new(),
            quick_tips_list_joke: Vec::new(),
        }
    }
}

impl GameLoadingState {
    /// zombie.gameStates.GameLoadingState.enter
    pub fn enter(&mut self, h: &mut impl GameLoadingHost) {
        self.load_quick_tip_list(h);
        if let Err(e) = h
            .world_map_images_reset()
            .and_then(|()| h.world_map_visited_reset())
            .and_then(|()| h.release_all_video_textures())
        {
            h.log_exception(&e);
        }
        if h.client() {
            let text = h.get_text("UI_DirectConnectionPortWarning", &[h.udp_port()]);
            self.width = (h.measure_string_x("NewMedium", &text) + 8) as f32;
            self.text = Some(text);
        }
        h.set_loaded_as_client(h.client());
        h.set_ok_to_save_on_exit(false);
        self.showed_ui = false;
        h.chunk_map_filenames_clear();
        h.detailed_info(&format!("Savefile name is \"{}\"", h.game_save_world()));
        self.game_loading_string.clear();
        if let Err(e) = h.load_dir_base("server").and_then(|()| h.finish_checksum()) {
            h.log_exception(&e);
        }
        h.scripts_loaded_after_lua();
        h.init_fbos();
        h.init_shaders();
        h.sky_box_instance();
        h.iso_puddles_instance();
        h.iso_water_instance();
        h.set_server_disconnected(false);
        if h.client() && !h.connected() {
            h.client_init();
            h.set_game_mode("Multiplayer");
            while h.client_id() == -1 {
                h.run_queued_events();
                h.sleep(10);
                h.client_update();
            }
            let name = format!("clienttest{}", h.client_id() & 255);
            h.set_game_save_world(&name);
            h.delete_save(&name);
            h.create_world(&name);
        }
        if h.game_save_world().is_empty() {
            h.log("No savefile directory was specified.  It's a bug.");
            h.do_loading_text(
                "No savefile directory was specified.  The game will now close.  Sorry!",
            );
            h.sleep(4000);
            h.system_exit(-1);
        }
        let dir = h.current_save_dir();
        if !Path::new(&dir).exists() && !h.no_save() {
            h.log("The savefile directory doesn't exist.  It's a bug.");
            h.do_loading_text(
                "The savefile directory doesn't exist.  The game will now close.  Sorry!",
            );
            h.sleep(4000);
            h.system_exit(-1);
        }
        if !h.no_save() {
            let dir = h.current_save_dir();
            h.ensure_subdirectories_exist(&dir);
        }
        if !h.client()
            && !h.server()
            && !h.tutorial()
            && !h.last_stand()
            && h.game_mode() != "Multiplayer"
        {
            let path = format!(
                "{}{}latestSave.ini",
                h.cache_dir(),
                std::path::MAIN_SEPARATOR
            );
            let text = format!("{}\r\n{}\r\n", h.world(), h.game_mode());
            if let Err(e) = std::fs::write(&path, text) {
                h.log_exception(&e.to_string());
            }
        }
        self.done = false;
        self.force_done = false;
        h.calc_chunk_width();
        h.set_initial_size();
        let width = h.chunk_grid_width() * 8;
        h.los_util_init(width, width);
        self.time = 0.0;
        self.stage = 0;
        self.click_to_skip_alpha = 1.0;
        self.click_to_skip_fade_in = false;
        self.start_time = h.current_time_millis();
        h.sound_purge();
        h.set_music_state("Loading");
        h.trigger_event("OnPreMapLoad");
        self.new_game = true;
        self.world_version_error = false;
        self.unexpected_error = false;
        self.player_created = false;
        self.converting_world = false;
        self.converting_file_count = 0;
        self.converting_file_max = -1;
        if h.file_in_current_save("map_ver.bin").exists() {
            self.new_game = false;
        }
        if h.client() {
            self.new_game = false;
        }
        if !self.new_game {
            self.stage = -1;
            self.screen_fader.start_fade_from_black();
            self.progress_fade_start_ms = 0;
        }
        h.world_dictionary_set_is_new_game(self.new_game);
        h.set_no_events_while_loading(true);
        h.set_suppress_lua_callbacks(true);
        h.set_ui_suspend(true);
        h.start_loader();
    }

    /// zombie.gameStates.GameLoadingState.loadQuickTipList
    fn load_quick_tip_list(&mut self, h: &impl GameLoadingHost) {
        self.quick_tips_list.clear();
        self.quick_tips_list_joke.clear();
        for key in h.ui_keys() {
            if key.starts_with("UI_quick_tip_joke") {
                self.quick_tips_list_joke.push(key);
            } else if key.starts_with("UI_quick_tip") {
                self.quick_tips_list.push(key);
            }
        }
    }

    /// zombie.gameStates.GameLoadingState.SendDone
    pub fn send_done(&mut self, h: &mut impl GameLoadingHost) {
        let seconds = (h.current_time_millis() - self.start_time + 999) / 1000;
        h.log(&format!("game loading took {seconds} seconds"));
        if !h.client() {
            self.done(h);
        } else {
            let millis = h.current_time_millis() - self.start_time;
            h.send_login_queue_done(millis);
        }
    }

    /// zombie.gameStates.GameLoadingState.Done
    pub fn done(&mut self, h: &mut impl GameLoadingHost) {
        self.done = true;
        h.set_no_events_while_loading(false);
    }

    /// zombie.gameStates.GameLoadingState.redirectState
    pub fn redirect_state(&self) -> GameLoadingRedirect {
        GameLoadingRedirect::Ingame
    }

    /// zombie.gameStates.GameLoadingState.exit
    pub fn exit(&mut self, h: &mut impl GameLoadingHost) {
        let use_ui_fbo = h.use_ui_fbo();
        h.set_use_ui_fbo(false);
        self.screen_fader.start_fade_to_black();
        while self.screen_fader.is_fading() {
            // zombie.ui.ScreenFader.preRender and postRender
            h.start_frame();
            h.end_frame();
            h.start_frame_ui();
            self.screen_fader.update(h.current_time_millis());
            h.render_fader(&self.screen_fader);
            h.end_frame_ui();
            if self.screen_fader.is_fading() {
                h.sleep(33);
            }
        }
        h.set_use_ui_fbo(use_ui_fbo);
        h.set_suppress_lua_callbacks(false);
        if h.client() {
            h.network_ai_params_init();
        }
        h.ui_init();
        h.trigger_on_create_player();
        h.clear_loader();
        self.done = false;
        self.stage = 0;
        h.camera_follow_player();
        if h.client() && !h.safehouse_allow_trepass() {
            let username = h.username();
            if let Some((x, y)) = h.safehouse_of_player(&username) {
                h.set_player_x(x as f32 - 1.0);
                h.set_player_y(y as f32 - 1.0);
            }
        }
        h.stop_music("");
        h.ambient_stream_init();
        if let Some(player) = h.asleep_player_index() {
            h.set_fade_before_ui(player, true);
            h.fade_out(player, 2.0);
            h.set_fade_time(player, 0.0);
            h.set_current_game_speed(3);
        }
        if !h.client() {
            h.check_missing_mods();
            h.check_missing_maps();
            h.set_loaded_mods();
            let path = h.file_name_in_current_save("mods.txt");
            h.write_mods_file(&path);
        }
        h.log(&format!("Game Mode: {}", h.game_mode()));
        h.log("Sandbox Options:");
        for (name, value) in h.sandbox_options() {
            h.log(&format!("{name} {value}"));
        }
        h.set_ok_to_save_on_exit(true);
    }

    /// zombie.gameStates.GameLoadingState.update
    pub fn update(&mut self, h: &mut impl GameLoadingHost) -> StateAction {
        if self.wait_for_asset_loading_to_finish1 && !h.is_loading_clothing_items() {
            if h.debug() {
                h.debug_outfits();
            }
            self.wait_for_asset_loading_to_finish1 = false;
        }
        if self.wait_for_asset_loading_to_finish2
            && !h.is_loading_animations()
            && !h.file_system_has_work()
        {
            self.wait_for_asset_loading_to_finish2 = false;
            h.exec_runtime_animation_scripts();
        }
        if !self.unexpected_error && !h.server_disconnected() && !self.player_wrong_ip {
            if !self.done
                || h.world_streamer_busy()
                || h.is_loading_animations()
                || !self.showed_click_to_skip
            {
                return StateAction::Remain;
            }
            if h.mouse_button_down(0) {
                self.force_done = true;
            }
            if h.joypad_a_pressed() {
                self.force_done = true;
            }
            if self.force_done {
                h.play_ui_sound("UIClickToStart");
                self.force_done = false;
                return StateAction::Continue;
            }
            return StateAction::Remain;
        }
        if !self.showed_ui {
            self.showed_ui = true;
            h.clear_player();
            h.ui_clear();
            h.lua_event_reset();
            h.lua_call("ISGameLoadingUI_OnGameLoadingUI");
            h.set_ui_suspend(false);
        }
        if h.key_down_raw(1) {
            h.client_shutdown();
            h.steam_shutdown();
            h.system_exit(1);
        }
        StateAction::Remain
    }
}
