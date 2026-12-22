//! The MenuSession as the host of LoadingQueueState and GameLoadingState (single player), for the window client's
//! `--menu --loading`. Real: text, fonts, textures, the black screen and fader, translations, mouse and keyboard, the
//! clock, the tip draws, the `server` Lua and the events. `IsoWorld.init` runs on `world_init_host` (the save's files
//! and the meta grid are real). Everything else that loads or saves the world, and the sounds, does nothing and is
//! reported once as `not ported: <member>`. The IngameState is not made: the session stays on the
//! loading screen. The loading thread runs on the game's thread, right after `enter`.
use std::collections::BTreeSet;
use std::path::PathBuf;

use super::client_boot::MenuSession;
use crate::zombie::core::sprite_renderer::SpriteRenderer;
use crate::zombie::game_states::game_loading_state::{GameLoadingHost, GameLoadingState};
use crate::zombie::game_states::loading_queue_state::{LoadingQueueHost, LoadingQueueState};
use crate::zombie::ui::screen_fader::ScreenFader;
use crate::zombie::ui::text_manager::TextManager;
use crate::zombie::ui::ui_font::UIFont;

/// The save folder the load names when the menu chose none (the forced `--loading` preview): nothing is read or
/// written there.
const SAVE_WORLD: &str = "loading-preview";

/// The two states and what the host keeps for them.
#[derive(Default)]
pub struct Loading {
    pub queue: LoadingQueueState,
    pub game: GameLoadingState,
    /// GameLoadingState.enter asked for its thread
    pub(super) start_loader: bool,
    /// The members the load reached that the port does not have.
    pub not_ported: BTreeSet<String>,
    /// SoundManager.instance's music state (setMusicState)
    pub sound: crate::zombie::audio::sound_manager::SoundManager,
    /// WorldMapVisited.instance
    pub world_map_visited: Option<crate::zombie::world_map::world_map_visited::WorldMapVisited>,
    /// ChunkMapFilenames.instance
    pub chunk_map_filenames: crate::zombie::chunk_map_filenames::ChunkMapFilenames,
    /// AnimatedTextures.textures: the walking man of `renderProgressIndicator`
    pub animated: crate::zombie::core::textures::animated_texture::AnimatedTextures,
}

/// AnimatedTextures.getTexture(relativePath) on the session: `ZomboidFileSystem.getString` names the file, which is
/// decoded (ImageData with its APNG frames) the first time it is asked for. None without a client's startup.
fn animated_texture_of<'a>(
    lm: &super::lua_manager::LuaManager,
    loading: &'a mut Loading,
    relative: &str,
) -> Option<&'a mut crate::zombie::core::textures::animated_texture::AnimatedTexture> {
    let c = lm.statics.state.client.borrow().clone()?;
    let path =
        c.fs.get_string(relative)
            .map_or_else(|| relative.to_string(), str::to_string);
    let root = c.textures.borrow().root().to_path_buf();
    Some(loading.animated.get_texture(&path, |p| {
        let bytes = std::fs::read(root.join(p)).ok()?;
        crate::zombie::core::textures::image_data::ImageData::from_png(&bytes).ok()
    }))
}

impl MenuSession {
    pub(super) fn not_ported(&mut self, member: &str) {
        if self.loading.not_ported.insert(member.to_string()) {
            eprintln!("not ported: {member}");
        }
    }

    /// Thread.sleep(millis) on the session: System.currentTimeMillis() moves on by `millis`, and stays ahead of the
    /// host's clock by it.
    pub(super) fn sleep_ms(&mut self, millis: i64) {
        self.slept_ms += millis.max(0);
        let c = &self.lm.platform.current_time_millis;
        c.set(c.get() + millis.max(0));
    }

    fn save_world(&self) -> String {
        let name = self.lm.statics.state.game.borrow().game_save_world.clone();
        if name.is_empty() {
            SAVE_WORLD.into()
        } else {
            name
        }
    }

    /// SoundManager.setMusicState; its `DebugType.General.warn` for an unknown name goes to the log. The FMOD global
    /// parameter that would play the state is a PLACEHOLDER (see audio::sound_manager).
    fn music_state(&mut self, state: &str) {
        if let Some(warning) = self.loading.sound.set_music_state(state) {
            eprintln!("{warning}");
        }
    }

    fn stub(&mut self, member: &str) -> Result<(), String> {
        self.not_ported(member);
        Ok(())
    }

    fn with_sr(&self, f: impl FnOnce(&mut SpriteRenderer)) {
        f(&mut self.lm.statics.state.sprite_renderer.borrow_mut());
    }

    /// TextManager.instance (None without a client's startup)
    fn with_text<R>(&self, f: impl FnOnce(&TextManager) -> R) -> Option<R> {
        let tm = super::exposed_methods::singleton(
            &self.lm.statics,
            super::exposer::class_named("zombie.ui.TextManager"),
        );
        let crate::se::krka::kahlua::vm::object::Object::Userdata(u) = tm else {
            return None;
        };
        let text = u
            .as_any()
            .downcast_ref::<super::exposed_client::TextManagerObject>()?;
        let r = f(&text.0.borrow());
        Some(r)
    }

    fn key_raw(&self, key: i32) -> bool {
        usize::try_from(key).is_ok_and(|k| self.lm.statics.state.keyboard.borrow().is_key_down(k))
    }

    /// The pixels of the animated frames' Textures made since the last call (`data_path`, `widthHw x heightHw` RGBA),
    /// for the window client to hand to its rasterizer: the port's stand-in for the TextureIDs' glTexImage2D.
    pub fn take_animated_uploads(
        &mut self,
    ) -> Vec<crate::zombie::core::textures::animated_texture::FrameUpload> {
        self.loading
            .animated
            .iter_mut()
            .flat_map(|t| t.take_uploads())
            .collect()
    }

    fn black_screen(&self) {
        let (w, h) = super::exposed_methods::core_size(&self.lm.statics);
        self.with_sr(|sr| sr.renderi(None, 0, 0, w, h, 0.0, 0.0, 0.0, 1.0));
    }
}

impl LoadingQueueHost for MenuSession {
    type ServerInformation = ();

    fn client(&self) -> bool {
        false
    }
    fn set_client(&mut self, _client: bool) {}
    fn has_connection(&self) -> bool {
        false
    }
    fn clear_connection(&mut self) {}
    fn connected(&self) -> bool {
        false
    }
    fn set_connected(&mut self, _connected: bool) {}
    fn send_login_queue_request(&mut self) -> Result<(), String> {
        self.stub("network.GameClient.sendLoginQueueRequest")
    }
    fn force_disconnect(&mut self, _reason: &str) {}
    fn process_connections(&mut self) {}
    fn joypad_a_pressed(&self) -> bool {
        false
    }
    fn key_down_raw(&self, key: i32) -> bool {
        self.key_raw(key)
    }
    fn set_music_state(&mut self, state: &str) {
        self.music_state(state);
    }
    fn warn(&mut self, message: &str) {
        eprintln!("{message}");
    }
    fn print_exception(&mut self, error: &str) {
        eprintln!("{error}");
    }
    fn render_black_screen(&mut self) {
        self.black_screen();
    }
    fn render_background(&mut self) {}
    fn active_mods_render_ui(&mut self) {}
    fn queue_ui_render(&mut self) {}
    fn queue_ui_set_place(&mut self, _place: i32) {}
    fn queue_ui_set_server_information(&mut self, _information: ()) {}
}

impl GameLoadingHost for MenuSession {
    // GameClient, ServerOptions: single player
    fn client(&self) -> bool {
        false
    }
    fn connected(&self) -> bool {
        false
    }
    fn client_init(&mut self) {}
    fn client_id(&self) -> i32 {
        -1
    }
    fn client_update(&mut self) {}
    fn send_login_queue_done(&mut self, _millis: i64) {}
    fn client_shutdown(&mut self) {}
    fn username(&self) -> String {
        String::new()
    }
    fn network_ai_params_init(&mut self) {}
    fn udp_port(&self) -> i32 {
        0
    }
    fn safehouse_allow_trepass(&self) -> bool {
        true
    }
    fn set_suppress_lua_callbacks(&mut self, _suppress: bool) {
        self.not_ported("Lua.LuaEventManager.suppressLuaCallbacks");
    }
    fn steam_shutdown(&mut self) {}

    // GameWindow
    fn set_loaded_as_client(&mut self, _loaded: bool) {}
    fn set_ok_to_save_on_exit(&mut self, _ok: bool) {}
    fn server_disconnected(&self) -> bool {
        false
    }
    fn set_server_disconnected(&mut self, _disconnected: bool) {}
    fn do_loading_text(&mut self, text: &str) {
        eprintln!("{text}");
    }
    /// GameWindow.fileSystem.hasWork: the window client's world assets still loading (`client_assets_loading`)
    fn file_system_has_work(&self) -> bool {
        self.client_assets_loading
    }
    fn joypad_a_pressed(&self) -> bool {
        false
    }

    // Core
    fn game_save_world(&self) -> String {
        self.save_world()
    }
    fn set_game_save_world(&mut self, name: &str) {
        self.lm.statics.state.game.borrow_mut().game_save_world = name.to_string();
    }
    fn game_mode(&self) -> String {
        self.lm.statics.state.game.borrow().game_mode.clone()
    }
    fn set_game_mode(&mut self, mode: &str) {
        self.lm.statics.state.game.borrow_mut().game_mode = mode.to_string();
    }
    fn tutorial(&self) -> bool {
        false
    }
    fn debug(&self) -> bool {
        false
    }
    fn no_save(&self) -> bool {
        true
    }
    fn init_fbos(&mut self) {
        self.not_ported("core.Core.initFBOs");
    }
    fn init_shaders(&mut self) {
        self.not_ported("core.Core.initShaders");
    }
    /// zombie.core.Core.setInitialSize: `initialHeight = height; initialWidth = width` (Core's int screen size, here
    /// the headless 1280x720 the port measures with).
    fn set_initial_size(&mut self) {
        let (w, h) = super::exposed_methods::core_size(&self.lm.statics);
        self.world_load.core_initial_size = (w as f32, h as f32);
    }
    fn server(&self) -> bool {
        false
    }

    // files
    fn current_save_dir(&self) -> String {
        let sep = std::path::MAIN_SEPARATOR;
        format!(
            "{}{sep}Saves{sep}{}{sep}{}",
            GameLoadingHost::cache_dir(self),
            GameLoadingHost::game_mode(self),
            self.save_world()
        )
    }
    fn file_in_current_save(&self, name: &str) -> PathBuf {
        PathBuf::from(self.current_save_dir()).join(name)
    }
    fn file_name_in_current_save(&self, name: &str) -> String {
        self.file_in_current_save(name)
            .to_string_lossy()
            .into_owned()
    }
    fn cache_dir(&self) -> String {
        self.lm
            .statics
            .cache_dir
            .borrow()
            .clone()
            .unwrap_or_default()
    }
    fn ensure_subdirectories_exist(&mut self, _dir: &str) {}
    fn world(&self) -> String {
        self.save_world()
    }
    fn delete_save(&mut self, _name: &str) {
        self.not_ported("Lua.LuaManager.GlobalObject.deleteSave");
    }
    fn create_world(&mut self, _name: &str) {
        self.not_ported("Lua.LuaManager.GlobalObject.createWorld");
    }

    // text
    fn get_text(&self, key: &str, _args: &[i32]) -> String {
        // the only caller with arguments is the multiplayer port warning
        self.lm
            .statics
            .state
            .client
            .borrow()
            .as_ref()
            .and_then(|c| c.translator.borrow_mut().get_text(key, &[]).ok())
            .unwrap_or_else(|| key.to_string())
    }
    fn ui_keys(&self) -> Vec<String> {
        let client = self.lm.statics.state.client.borrow();
        let Some(c) = client.as_ref() else {
            return Vec::new();
        };
        let translator = c.translator.borrow();
        let Some(ui) = translator.map("UI") else {
            return Vec::new();
        };
        let mut keys: Vec<&str> = ui.keys().map(String::as_str).collect();
        // ponytail: Java's HashMap order by bucket; two tips sharing a bucket may swap (the file order is not kept)
        keys.sort_unstable();
        crate::java::hash_map_order(&keys)
            .into_iter()
            .map(|i| keys[i].to_string())
            .collect()
    }
    fn measure_string_x(&self, font: &str, text: &str) -> i32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        self.with_text(|t| {
            t.measure_string_x(UIFont::from_string(font), Some(&text))
                .ok()
        })
        .flatten()
        .unwrap_or(0)
    }

    // log
    fn log(&mut self, message: &str) {
        println!("{message}");
    }
    fn detailed_info(&mut self, message: &str) {
        println!("{message}");
    }
    fn log_exception(&mut self, error: &str) {
        eprintln!("{error}");
    }

    // world and assets
    fn world_map_images_reset(&mut self) -> Result<(), String> {
        self.lm.statics.state.world_map_images.borrow_mut().reset();
        Ok(())
    }
    fn world_map_visited_reset(&mut self) -> Result<(), String> {
        crate::zombie::world_map::world_map_visited::WorldMapVisited::reset(
            &mut self.loading.world_map_visited,
        );
        Ok(())
    }
    fn release_all_video_textures(&mut self) -> Result<(), String> {
        self.main_screen_state.video_tex = None;
        Ok(())
    }
    fn chunk_map_filenames_clear(&mut self) {
        self.loading.chunk_map_filenames.clear();
    }
    fn load_dir_base(&mut self, dir: &str) -> Result<(), String> {
        self.lm
            .load_dir_base(dir)
            .map_err(|e| format!("LoadDirBase {dir}: {e:?}"))
    }
    fn finish_checksum(&mut self) -> Result<(), String> {
        self.stub("network.NetChecksum.comparer.beginCompare")
    }
    fn scripts_loaded_after_lua(&mut self) {
        self.not_ported("scripting.ScriptManager.LoadedAfterLua");
    }
    fn sky_box_instance(&mut self) {
        self.not_ported("iso.sprite.SkyBox.getInstance");
    }
    fn iso_puddles_instance(&mut self) {
        self.not_ported("iso.IsoPuddles.getInstance");
    }
    fn iso_water_instance(&mut self) {
        self.not_ported("iso.IsoWater.getInstance");
    }
    /// IsoChunkMap.CalcChunkWidth on the session's screen size. The World.ChunkMap.* sizes are debug-only options,
    /// false outside `-debug`; reading them in a debug session is NOT PORTED (taken as false).
    fn calc_chunk_width(&mut self) {
        let (w, h) = super::exposed_methods::core_size(&self.lm.statics);
        self.world_load
            .grid
            .borrow_mut()
            .chunks
            .calc_chunk_width([false; 5], w, h);
    }
    fn chunk_grid_width(&self) -> i32 {
        self.world_load.grid.borrow().chunks.chunk_grid_width
    }
    fn los_util_init(&mut self, _width: i32, _height: i32) {
        self.not_ported("iso.LosUtil.init");
    }
    fn world_dictionary_set_is_new_game(&mut self, _new_game: bool) {
        self.not_ported("world.WorldDictionary.setIsNewGame");
    }
    fn is_loading_clothing_items(&self) -> bool {
        false
    }
    fn debug_outfits(&mut self) {}
    fn is_loading_animations(&self) -> bool {
        false
    }
    fn exec_runtime_animation_scripts(&mut self) {
        self.not_ported("core.skinnedmodel.ModelManager.execRuntimeAnimationScripts");
    }
    /// WorldStreamer.instance.isBusy: the client's prefetched World Streamer worker (`world_streamer_busy`) has not
    /// made its first snapshot yet.
    fn world_streamer_busy(&self) -> bool {
        self.world_streamer_busy
    }

    // input, sound, time, process
    fn mouse_button_down(&self, button: i32) -> bool {
        usize::try_from(button)
            .is_ok_and(|b| self.lm.statics.state.mouse.borrow().is_button_down(b))
    }
    fn key_down_raw(&self, key: i32) -> bool {
        self.key_raw(key)
    }
    fn set_no_events_while_loading(&mut self, _no_events: bool) {}
    fn sound_purge(&mut self) {
        self.not_ported("SoundManager.purge");
    }
    fn set_music_state(&mut self, state: &str) {
        self.music_state(state);
    }
    fn stop_music(&mut self, _name: &str) {
        self.not_ported("SoundManager.StopMusic");
    }
    fn play_ui_sound(&mut self, _name: &str) {
        self.not_ported("SoundManager.playUISound");
    }
    fn ambient_stream_init(&mut self) {
        self.not_ported("AmbientStreamManager.init");
    }
    fn current_time_millis(&self) -> i64 {
        self.lm.platform.current_time_millis.get()
    }
    /// Thread.sleep: nothing waits here; System.currentTimeMillis() moves on by `millis` (exit's fade to black reads it).
    fn sleep(&mut self, millis: i64) {
        self.sleep_ms(millis);
    }
    fn system_exit(&mut self, _code: i32) {
        self.not_ported("System.exit");
    }
    fn start_loader(&mut self) {
        self.loading.start_loader = true;
    }
    fn clear_loader(&mut self) {}

    // Lua and UI
    fn run_queued_events(&mut self) {}
    fn trigger_event(&mut self, name: &str) {
        if let Err(e) = self.fire(name, &[]) {
            eprintln!("{e}");
        }
    }
    /// `LuaEventManager.triggerEvent("OnCreatePlayer", 0, IsoPlayer.players[0])`: the player IsoCell.LoadPlayer made
    /// (nil when none), the opaque IsoPlayer object `getSpecificPlayer(0)` and `getPlayer()` also give: its methods are
    /// NOT PORTED (each call is reported).
    fn trigger_on_create_player(&mut self) {
        use crate::se::krka::kahlua::vm::object::Object;
        let player = self.lm.statics.state.iso_players.borrow()[0]
            .clone()
            .unwrap_or(Object::Nil);
        if let Err(e) = self.fire("OnCreatePlayer", &[Object::Number(0.0), player]) {
            eprintln!("{e}");
        }
    }
    fn lua_event_reset(&mut self) {
        self.not_ported("Lua.LuaEventManager.Reset");
    }
    fn lua_call(&mut self, function: &str) {
        self.not_ported(function);
    }
    fn set_ui_suspend(&mut self, suspend: bool) {
        super::exposed_ui::ui_manager(&self.lm.statics)
            .borrow_mut()
            .suspend = suspend;
    }
    fn use_ui_fbo(&self) -> bool {
        false
    }
    fn set_use_ui_fbo(&mut self, _use_ui_fbo: bool) {}
    fn ui_clear(&mut self) {
        self.not_ported("ui.UIManager.clearArrays");
    }
    /// zombie.ui.UIManager.init: `showPausedMessage`, the UI list cleared (the loading screen's elements go), a new
    /// SpeedControls (`SpeedControls.instance`), `visibleAllUi`; with a player the SpeedControls join the UI list and
    /// UIManager.resize places them (`speed_controls_resize`). NOT PORTED: debugUI, the fade infos, the picked objects,
    /// and the Clock (the host draws it after the UI: `MenuSession::render_clock`), ObjectTooltip, UIDebugConsole,
    /// MoodlesUI and the ActionProgressBars it also adds.
    fn ui_init(&mut self) {
        let s = self.lm.statics.clone();
        {
            let mut ui = super::exposed_ui::ui_manager(&s).borrow_mut();
            ui.show_paused_message = true;
            ui.ui.clear();
        }
        let controls = s.state.client.borrow().clone().map(|client| {
            let mut textures = client.textures.borrow_mut();
            let root = textures.root().to_path_buf();
            let mut load = |name: &str| {
                let t = textures.get_shared_texture(&client.fs, Some(name))?;
                let (w, h) = {
                    let mut tb = t.borrow_mut();
                    (
                        tb.get_width(&root, &mut textures.png_size),
                        tb.get_height(&root, &mut textures.png_size),
                    )
                };
                Some((t, w, h))
            };
            crate::zombie::ui::speed_controls::SpeedControlsObject::new(s.debug, &mut load)
        });
        let has_player = self.world_load.player0.is_some();
        {
            let mut ui = super::exposed_ui::ui_manager(&s).borrow_mut();
            ui.speed.exists = controls.is_some();
            ui.speed_controls = controls
                .clone()
                .map(|c| c as std::rc::Rc<dyn crate::se::krka::kahlua::vm::object::Userdata>);
            ui.visible_all_ui = true;
            if has_player {
                if let Some(c) = &ui.speed_controls {
                    let c = c.clone();
                    ui.ui.push(c);
                }
            }
        }
        if has_player {
            // UIManager.resize before the host's Clock exists: placed as for a hidden clock at y 10
            super::client_boot::speed_controls_resize(&s, false, 10.0, 0.0, true);
            self.not_ported("ui.UIManager.init (Clock, ObjectTooltip, UIDebugConsole, MoodlesUI, ActionProgressBar)");
        }
    }
    fn set_fade_before_ui(&mut self, _player: i32, _fade: bool) {}
    fn fade_out(&mut self, _player: i32, _seconds: f64) {}
    fn set_fade_time(&mut self, _player: i32, _time: f64) {}
    fn set_current_game_speed(&mut self, _speed: i32) {}
    fn render_fader(&mut self, fader: &ScreenFader) {
        let (w, h) = super::exposed_methods::core_size(&self.lm.statics);
        self.with_sr(|sr| fader.render(sr, w, h));
    }

    // player: exit's, which a session that never leaves the loading screen does not reach
    fn clear_player(&mut self) {
        self.not_ported("characters.IsoPlayer.setInstance(null)");
    }
    fn camera_follow_player(&mut self) {
        self.not_ported("iso.IsoCamera.SetCharacterToFollow");
    }
    fn safehouse_of_player(&self, _username: &str) -> Option<(i32, i32)> {
        None
    }
    fn set_player_x(&mut self, _x: f32) {}
    fn set_player_y(&mut self, _y: f32) {}
    fn asleep_player_index(&self) -> Option<i32> {
        None
    }

    // render
    fn screen_width(&self) -> i32 {
        super::exposed_methods::core_size(&self.lm.statics).0
    }
    fn screen_height(&self) -> i32 {
        super::exposed_methods::core_size(&self.lm.statics).1
    }
    // GameTime's InMenu getters leave out the game speed, which is 1 here: the plain ones. The window host does not
    // move fpsMultiplier, so these count frames, not time.
    fn multiplier_in_menu(&self) -> f32 {
        self.game_time().get_multiplier()
    }
    fn time_delta_in_menu(&self) -> f32 {
        self.game_time().get_time_delta()
    }
    fn thirty_fps_multiplier_in_menu(&self) -> f32 {
        self.game_time().get_thirty_fps_multiplier()
    }
    fn font_height(&self, font: &str) -> i32 {
        self.with_text(|t| t.get_font_height(UIFont::from_string(font)).ok())
            .flatten()
            .unwrap_or(0)
    }
    fn line_height(&self, font: &str) -> i32 {
        self.font_height(font)
    }
    fn draw_string(&mut self, font: &str, x: f64, y: f64, text: &str, rgba: [f64; 4]) {
        let text: Vec<u16> = text.encode_utf16().collect();
        self.with_text(|t| {
            self.with_sr(|sr| {
                // Err: no font, which the original throws and every client has
                let _ = t.draw_string(sr, UIFont::from_string(font), (x, y), Some(&text), rgba);
            });
        });
    }
    fn draw_string_centre(&mut self, font: &str, x: f64, y: f64, text: &str, rgba: [f64; 4]) {
        let text: Vec<u16> = text.encode_utf16().collect();
        self.with_text(|t| {
            self.with_sr(|sr| {
                let _ =
                    t.draw_string_centre(sr, UIFont::from_string(font), (x, y), Some(&text), rgba);
            });
        });
    }
    fn render_black_screen(&mut self) {
        self.black_screen();
    }
    fn render_rect(&mut self, [x, y, w, h]: [f32; 4], [r, g, b, a]: [f32; 4]) {
        self.with_sr(|sr| sr.renderi(None, x as i32, y as i32, w as i32, h as i32, r, g, b, a));
    }
    fn shared_texture(&mut self, path: &str) -> Option<(i32, i32)> {
        let c = self.lm.statics.state.client.borrow().clone()?;
        let mut textures = c.textures.borrow_mut();
        let t = textures.get_shared_texture(&c.fs, Some(path))?;
        let root = textures.root().to_path_buf();
        let mut t = t.borrow_mut();
        Some((
            t.get_width(&root, &mut textures.png_size),
            t.get_height(&root, &mut textures.png_size),
        ))
    }
    fn render_texture(&mut self, path: &str, [x, y, w, h]: [i32; 4], alpha: f32) {
        let Some(c) = self.lm.statics.state.client.borrow().clone() else {
            return;
        };
        let t = c
            .textures
            .borrow_mut()
            .get_shared_texture(&c.fs, Some(path));
        self.with_sr(|sr| sr.renderi(t.as_ref(), x, y, w, h, 1.0, 1.0, 1.0, alpha));
    }
    /// AnimatedTextures.getTexture(path), then `isReady()` and `(getWidth(), getHeight())`. The original's asset
    /// loads on a file-system thread, so it is not ready for the first frames; here the file is decoded at once
    /// (PLACEHOLDER for those frames).
    fn animated_texture(&mut self, path: &str) -> Option<(i32, i32)> {
        let t = animated_texture_of(&self.lm, &mut self.loading, path)?;
        t.is_ready().then(|| (t.get_width(), t.get_height()))
    }
    /// AnimatedTexture.render(x, y, w, h, 1, 1, 1, alpha) with System.currentTimeMillis() the session's clock; the
    /// draw is SpriteRenderer.renderi of the frame's Texture.
    fn render_animated_texture(&mut self, path: &str, [x, y, w, h]: [i32; 4], alpha: f32) {
        let now = self.lm.platform.current_time_millis.get();
        let mut sr = self.lm.statics.state.sprite_renderer.borrow_mut();
        let Some(texture) = animated_texture_of(&self.lm, &mut self.loading, path) else {
            return;
        };
        texture.render(
            now,
            [x, y, w, h],
            [1.0, 1.0, 1.0, alpha],
            &mut |t, [x, y, w, h], [r, g, b, a]| sr.renderi(Some(t), x, y, w, h, r, g, b, a),
        );
    }
    /// SandboxOptions.instance.lore.speed.getValue(): the session's SandboxOptions (the load fills it from the save);
    /// its default (2, Fast Shamblers) before any Lua or load made the instance.
    fn zombie_speed(&self) -> i32 {
        let sandbox = self.lm.statics.state.sandbox_options.borrow();
        match sandbox.as_ref() {
            Some(o) => o.0.borrow().get_int("ZombieLore.Speed").unwrap_or(2),
            None => crate::zombie::sandbox_options_table::OPTIONS
                .iter()
                .find(|d| d.name == "ZombieLore.Speed")
                .and_then(|d| match d.kind {
                    crate::zombie::sandbox_options::Kind::Enum { default, .. } => Some(default),
                    _ => None,
                })
                .unwrap_or(2),
        }
    }
    fn rand_next(&mut self, n: i32) -> i32 {
        let client = self.lm.statics.state.client.borrow();
        client
            .as_ref()
            .map_or(0, |c| c.rand_standard.borrow_mut().next(n))
    }
    fn rand_next_bool(&mut self, n: i32) -> bool {
        let client = self.lm.statics.state.client.borrow();
        client
            .as_ref()
            .is_some_and(|c| c.rand_standard.borrow_mut().next_bool(n))
    }
    fn kick_reason(&self) -> Option<String> {
        None
    }
    fn converting_version(&self) -> i32 {
        0
    }
    fn steam_connection(&self) -> bool {
        false
    }
    fn joypad_in_use(&self) -> bool {
        false
    }
    fn controller_button_style(&self) -> i32 {
        1
    }
    fn active_mods_render_ui(&mut self) {}

    // the loading thread, on the game's thread: its waits are one `update`
    fn wait_asset_lock(&mut self, state: &mut GameLoadingState, _lock: i32) {
        state.update(self);
    }
    /// The window client loads its assets between frames: the thread gives the frame back at assetLock2
    fn loader_parks_at_asset_lock2(&self) -> bool {
        self.client_assets_loading
    }
    fn game_mode_cache_dir(&self) -> String {
        let sep = std::path::MAIN_SEPARATOR;
        format!(
            "{}{sep}Saves{sep}{}",
            GameLoadingHost::cache_dir(self),
            GameLoadingHost::game_mode(self)
        )
    }
    fn load_all_vehicle_textures(&mut self) -> Result<(), String> {
        self.stub("vehicles.BaseVehicle.LoadAllVehicleTextures")
    }
    fn game_loading_request_data(&mut self) -> Result<(), String> {
        self.stub("network.GameClient.GameLoadingRequestData")
    }
    fn new_tutorial_manager(&mut self) -> Result<(), String> {
        self.stub("TutorialManager")
    }
    fn new_game_time(&mut self) -> Result<(), String> {
        self.stub("GameTime")
    }
    fn new_climate_manager(&mut self) -> Result<(), String> {
        self.stub("iso.weather.ClimateManager")
    }
    fn spawn_region(&mut self) -> String {
        String::new()
    }
    fn new_iso_world(&mut self, _spawn_region: &str) -> Result<(), String> {
        self.stub("iso.IsoWorld")
    }
    fn test_thread_crash(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn iso_world_init(&mut self) -> Result<(), String> {
        super::world_init_host::iso_world_init(self)
    }
    fn debug_general(&mut self, message: &str) {
        println!("{message}");
    }
    fn server_global_objects_init(&mut self) -> Result<(), String> {
        self.stub("globalObjects.SGlobalObjects.initSystems")
    }
    fn client_global_objects_init(&mut self) -> Result<(), String> {
        self.trigger_event("OnCGlobalObjectSystemInit");
        Ok(())
    }
    fn object_picker_init(&mut self) -> Result<(), String> {
        self.stub("iso.IsoObjectPicker.Init")
    }
    fn tutorial_init(&mut self) -> Result<(), String> {
        self.stub("TutorialManager.init")
    }
    fn saved_world_version(&self) -> i32 {
        253
    }
    fn save_game(&mut self) -> Result<(), String> {
        self.stub("GameWindow.save")
    }
    fn init_allowed_chat_icons(&mut self) -> Result<(), String> {
        self.stub("chat.ChatUtility.InitAllowedChatIcons")
    }
    fn chat_manager_init(&mut self) -> Result<(), String> {
        self.stub("chat.ChatManager.init")
    }
    fn start_loading_physics_meshes(&mut self) -> Result<(), String> {
        self.stub("core.physics.Bullet.startLoadingPhysicsMeshes")
    }
    fn load_texture(&mut self, _path: &str, _flags: Option<i32>) -> Result<(), String> {
        self.stub("core.textures.Texture.getSharedTexture (world textures)")
    }
    fn fbo_game_loaded(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn init_physics_meshes(&mut self) -> Result<(), String> {
        self.stub("core.physics.Bullet.initPhysicsMeshes")
    }
    fn init_table_stories(&mut self) -> Result<(), String> {
        self.stub("randomizedWorld.randomizedDeadSurvivor.RDSTableStory.init")
    }
    fn visit_players_on_game_loading(&mut self) -> Result<(), String> {
        self.stub("savefile.PlayerDBHelper.visitPlayers")
    }

    // mods and sandbox: exit's
    fn check_missing_mods(&mut self) {}
    fn check_missing_maps(&mut self) {}
    /// zombie.modding.ActiveMods.setLoadedMods(ActiveMods.getById("currentGame"))
    fn set_loaded_mods(&mut self) {
        let mut all = self.lm.statics.state.active_mods.borrow_mut();
        if let Ok(i) = all.get_by_id("currentGame") {
            all.set_loaded_mods(i);
        }
    }
    /// zombie.modding.ActiveModsFile.write(path, ActiveMods.getById("currentGame")): the save's `mods.txt`, which
    /// MainScreen.checkSaveFile reads through getSaveInfo (`saveInfo.activeMods`) when Continue is clicked. Written
    /// although this host's `no_save` is true: that flag stands in for the stubbed save directory set-up, while the
    /// client writes the save itself (`new_game_save.rs`), as the original does with `Core.isNoSave()` false. The save
    /// folder is created first in case the client has not written it yet. checkMissingMods / checkMissingMaps
    /// before it are still no-ops (PLACEHOLDER: right for the vanilla game, which has no mods).
    fn write_mods_file(&mut self, path: &str) {
        let list = {
            let mut all = self.lm.statics.state.active_mods.borrow_mut();
            match all.get_by_id("currentGame") {
                Ok(i) => all.get(i).clone(),
                Err(_) => return,
            }
        };
        if let Some(dir) = std::path::Path::new(path).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if !crate::zombie::modding::active_mods_file::write(path, &list) {
            self.not_ported(&format!("modding.ActiveModsFile.write failed: {path}"));
        }
    }
    fn sandbox_options(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

/// The loading thread's `run`, on the caller's thread (the state is lent out so it can borrow the session).
pub(super) fn run_loader_if_started(s: &mut MenuSession) {
    if std::mem::take(&mut s.loading.start_loader) {
        let mut state = std::mem::take(&mut s.loading.game);
        state.run_loader(s);
        s.loading.game = state;
    }
}
