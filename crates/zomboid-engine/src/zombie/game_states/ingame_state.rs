//! zombie.gameStates.IngameState: the state the game plays in. This port is the class's own control flow; everything it
//! reads or calls outside its fields is the host's `IngameHost`. The class is almost entirely calls out (a `Reach.java`
//! run from `enter`, `update`, `render` or `exit` reaches 7000 to 13000 methods), so a call out is named by the Java
//! member it makes instead of having a trait method each: `call("iso.IsoWorld.update")` (the package without `zombie.`),
//! a one-argument call as `name(value)` with `_` for an object, a static write as `name=value`.
//!
//! ponytail: members are strings; give the host typed methods when a real one implements it.
//!
//! Not ported: what the calls do (the host's).
use crate::java::float_to_string;
use crate::zombie::ui::screen_fader::ScreenFader;

/// What IngameState reads and calls outside its own fields.
pub trait IngameHost {
    /// A call or static write made for its effect. `Err` is the exception it throws.
    fn call(&mut self, member: &str) -> Result<(), String>;
    /// A boolean the class reads: a static field or a method answering boolean.
    fn flag(&mut self, member: &str) -> bool;
    /// ExceptionLogger.logException
    fn log_exception(&mut self, error: &str);
    /// System.currentTimeMillis()
    fn current_time_millis(&mut self) -> i64;
    /// Thread.sleep
    fn sleep(&mut self, millis: i64);
    /// SpriteRenderer.instance.renderi(null, 0, 0, w, h, 0, 0, 0, a): ScreenFader.render's quad
    fn render_fader(&mut self, alpha: f32);

    // players
    /// IsoPlayer.numPlayers
    fn num_players(&mut self) -> i32;
    /// IsoPlayer.players[i] != null
    fn has_player(&mut self, i: usize) -> bool;
    /// IsoPlayer.setInstance(IsoPlayer.players[i])
    fn set_player_instance(&mut self, i: usize);
    /// IsoCamera.setCameraCharacter(IsoPlayer.players[i])
    fn set_camera_character(&mut self, i: usize);
    /// Core.getInstance().StartFrame(n, clear)
    fn start_frame(&mut self, n: i32, clear: bool);
    /// Core.getInstance().StartFrameUI()
    fn start_frame_ui(&mut self) -> bool;

    // enter and exit
    /// IsoPlayer.getInstance().onlineId
    fn online_id(&mut self) -> i32;
    /// Core.getInstance().getGameMode()
    fn game_mode(&mut self) -> String;
    /// SteamFriends.UpdateRichPresenceConnectionInfo
    fn rich_presence(&mut self, status: &str, connect: &str);
    /// GameClient.ip + ":" + GameClient.port
    fn server_address(&mut self) -> String;
    /// IsoWorld.instance.currentCell.chunkMap.length
    fn chunk_maps(&mut self) -> usize;
    /// IsoChunkMap.chunkGridWidth
    fn chunk_grid_width(&mut self) -> i32;
    /// IsoWorld.instance.currentCell.chunkMap[map].getChunk(x, y), as the host's chunk id
    fn get_chunk(&mut self, map: usize, x: i32, y: i32) -> Option<usize>;
    /// The chunk's `refs`: the chunk maps holding it
    fn chunk_refs(&mut self, chunk: usize) -> &mut Vec<usize>;
}

/// The state `redirect_state` leaves for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IngameRedirect {
    MainScreen,
    ServerDisconnect,
}

impl IngameRedirect {
    /// The Java class's name.
    pub fn class_name(&self) -> &'static str {
        match self {
            IngameRedirect::MainScreen => "zombie.gameStates.MainScreenState",
            IngameRedirect::ServerDisconnect => "zombie.gameStates.ServerDisconnectState",
        }
    }
}

/// zombie.gameStates.IngameState; Java's statics are fields here.
#[derive(Debug)]
pub struct IngameState {
    pub wait_mul: i32,
    pub number_ticks: i64,
    pub paused: bool,
    pub save_delay: f32,
    pub redirect: Option<IngameRedirect>,
    pub did_server_disconnect_state: bool,
    pub fps_key_down: bool,
    pub tick_count: i32,
    pub show_animation_viewer: bool,
    pub show_attachment_editor: bool,
    pub show_chunk_debugger: bool,
    pub show_sprite_model_editor: bool,
    pub show_tile_geometry_editor: bool,
    pub show_global_object_debugger: bool,
    pub show_vehicle_editor: Option<String>,
    pub show_world_map_editor: Option<String>,
    pub show_seam_editor: bool,
    pub loading: bool,
}

/// `exit`'s stops, after the world streamer is idle.
const EXIT_STOPS: [&str; 5] = [
    "iso.WorldStreamer.stop",
    "iso.LightingThread.stop",
    "MapCollisionData.stop",
    "characters.animals.AnimalPopulationManager.stop",
    "popman.ZombiePopulationManager.stop",
];

/// `exit`'s resets of the world, up to the player database.
const EXIT_WORLD: [&str; 34] = [
    "iso.weather.fx.WeatherFxMask.destroy",
    "iso.areas.isoregion.IsoRegions.reset",
    "iso.weather.Temperature.reset",
    "iso.WorldMarkers.reset",
    "iso.IsoMarkers.reset",
    "iso.SearchMode.reset",
    "radio.ZomboidRadio.Reset",
    "iso.objects.IsoWaveSignal.Reset",
    "entity.GameEntityManager.Reset",
    "entity.components.spriteconfig.SpriteConfigManager.Reset",
    "entity.components.fluids.Fluid.Reset",
    "entity.energy.Energy.Reset",
    "entity.components.crafting.recipe.CraftRecipeManager.Reset",
    "erosion.ErosionGlobals.Reset",
    "iso.objects.IsoGenerator.Reset",
    "core.stash.StashSystem.Reset",
    "LootRespawn.Reset",
    "vehicles.VehicleCache.Reset",
    "vehicles.VehicleIDMap.Reset",
    "iso.IsoWorld.KillCell",
    "inventory.ItemSoundManager.Reset",
    "iso.IsoChunk.Reset",
    "network.ChunkChecksum.Reset",
    "network.ClientServerMap.Reset",
    "spnetwork.SinglePlayerClient.Reset",
    "spnetwork.SinglePlayerServer.Reset",
    "network.PassengerMap.Reset",
    "core.skinnedmodel.DeadBodyAtlas.Reset",
    "core.skinnedmodel.model.WorldItemAtlas.Reset",
    "iso.fboRenderChunk.FBORenderCorpses.Reset",
    "iso.fboRenderChunk.FBORenderItems.Reset",
    "iso.fboRenderChunk.FBORenderChunkManager.Reset",
    "iso.fboRenderChunk.FBORenderCell.Reset",
    "iso.sprite.CorpseFlies.Reset",
];

/// `exit`'s resets after the player database.
const EXIT_DEFINITIONS: [&str; 7] = [
    "vehicles.VehiclesDB2.Reset",
    "worldMap.WorldMap.Reset",
    "characters.animals.AnimalDefinitions.Reset",
    "characters.animals.AnimalZones.Reset",
    "characters.animals.MigrationGroupDefinitions.Reset",
    "iso.areas.DesignationZone.Reset",
    "iso.areas.DesignationZoneAnimal.Reset",
];

/// `exit`'s new singletons and the resets of the game's data, up to the sound update.
const EXIT_DATA: [&str; 66] = [
    "new iso.WorldStreamer",
    "core.physics.WorldSimulation.destroy",
    "new core.physics.WorldSimulation",
    "debug.DebugType.debugln(IngameState.exit 8)",
    "VirtualZombieManager.Reset",
    "new VirtualZombieManager",
    "new ReanimatedPlayers",
    "GameSounds.Reset",
    "vehicles.VehicleType.Reset",
    "vehicles.VirtualVehicleManager.Reset",
    "text.templating.TemplateText.Reset",
    "CombatManager.Reset",
    "iso.weather.ClimateMoon.Reset",
    "iso.weather.ClimateManager.Reset",
    "Lua.LuaEventManager.Reset",
    "Lua.MapObjects.Reset",
    "globalObjects.CGlobalObjects.Reset",
    "globalObjects.SGlobalObjects.Reset",
    "BaseAmbientStreamManager.stop",
    "BaseSoundManager.stop",
    "characters.IsoPlayer.setInstance(_)",
    "iso.IsoCamera.clearCameraCharacter",
    "ui.TutorialManager.stealControl=false",
    "ui.UIManager.init",
    "scripting.objects.RegistryReset.resetAll",
    "scripting.ScriptManager.Reset",
    "core.skinnedmodel.population.ClothingDecals.Reset",
    "core.skinnedmodel.population.BeardStyles.Reset",
    "core.skinnedmodel.population.HairStyles.Reset",
    "core.skinnedmodel.population.OutfitManager.Reset",
    "core.skinnedmodel.advancedanimation.AnimationSet.Reset",
    "GameSounds.Reset",
    "characters.SurvivorFactory.Reset",
    "gameStates.ChooseGameInfo.Reset",
    "characters.AttachedItems.AttachedLocations.Reset",
    "characters.WornItems.BodyLocations.reset",
    "iso.ContainerOverlays.Reset",
    "iso.BentFences.Reset",
    "iso.BrokenFences.Reset",
    "iso.TileOverlays.Reset",
    "Lua.LuaHookManager.Reset",
    "characters.skills.CustomPerks.Reset",
    "characters.skills.PerkFactory.Reset",
    "sandbox.CustomSandboxOptions.Reset",
    "SandboxOptions.Reset",
    "Lua.LuaManager.init",
    "input.JoypadManager.Reset",
    "input.GameKeyboard.doLuaKeyPressed=true",
    "GameWindow.activatedJoyPad=null",
    "GameWindow.okToSaveOnExit=false",
    "GameWindow.loadedAsClient=false",
    "core.Core.lastStand=false",
    "core.Core.challengeId=null",
    "core.Core.tutorial=false",
    "core.Core.setChallenge(false)",
    "core.Core.setForceSnow(false)",
    "core.Core.setZombieGroupSound(true)",
    "core.Core.setFlashIsoCursor(false)",
    "SystemDisabler.Reset",
    "core.textures.Texture.nullTextures.clear",
    "core.textures.NinePatchTexture.Reset",
    "spriteModel.SpriteModelManager.Reset",
    "tileDepth.TileGeometryManager.Reset",
    "tileDepth.TileDepthTextureManager.Reset",
    "seams.SeamManager.Reset",
    "seating.SeatingManager.Reset",
];

impl Default for IngameState {
    fn default() -> Self {
        IngameState {
            wait_mul: 20,
            number_ticks: 0,
            paused: false,
            save_delay: 0.0,
            redirect: None,
            did_server_disconnect_state: false,
            fps_key_down: false,
            tick_count: 0,
            show_animation_viewer: false,
            show_attachment_editor: false,
            show_chunk_debugger: false,
            show_sprite_model_editor: false,
            show_tile_geometry_editor: false,
            show_global_object_debugger: false,
            show_vehicle_editor: None,
            show_world_map_editor: None,
            show_seam_editor: false,
            loading: false,
        }
    }
}

fn calls(h: &mut impl IngameHost, members: &[&str]) -> Result<(), String> {
    members.iter().try_for_each(|m| h.call(m))
}

fn exit_debug(h: &mut impl IngameHost, text: &str) -> Result<(), String> {
    h.call(&format!("debug.DebugType.debugln({text})"))
}

impl IngameState {
    /// zombie.gameStates.IngameState.IngameState
    pub fn new(h: &mut impl IngameHost) -> Result<Self, String> {
        h.call("characters.IsoPlayer.visitAllPlayers(_)")?;
        Ok(IngameState::default())
    }

    /// zombie.gameStates.IngameState.enter
    pub fn enter(&mut self, h: &mut impl IngameHost) -> Result<(), String> {
        self.loading = true;
        let ui_fbo = h.flag("core.Core.supportsFBO") && h.flag("core.Core.getOptionUIFBO");
        h.call(&format!("ui.UIManager.useUiFbo={ui_fbo}"))?;
        if !h.flag("core.Core.getUseShaders") {
            h.call("core.SceneShaderStore.weatherShader=null")?;
        }

        calls(
            h,
            &[
                "GameSounds.fix3DListenerPosition(false)",
                "characters.IsoPlayer.updateUsername",
                "characters.IsoPlayer.setSceneCulled(false)",
                "inventory.ItemContainer.addItemsToProcessItems",
                "ZombieSpawnRecorder.init",
            ],
        )?;
        if !h.flag("network.GameServer.server") {
            h.call("iso.IsoChunkMap.processAllLoadGridSquare")?;
            h.call("iso.IsoChunkMap.update")?;
            if !h.flag("network.GameClient.client") {
                h.call("vehicles.VehiclesDB2.loadVehiclesInMeta")?;
                h.call("iso.LightingThread.GameLoadingUpdate")?;
            }
        }

        self.loading = false;
        if let Err(e) = h.call("MapCollisionData.startGame") {
            h.log_exception(&e);
        }

        h.call("iso.IsoCell.putInVehicle(_)")?;
        let music = if h.game_mode() == "Tutorial" {
            "Tutorial"
        } else {
            "InGame"
        };
        h.call(&format!("BaseSoundManager.setMusicState({music})"))?;
        calls(
            h,
            &[
                "iso.weather.ClimateManager.update",
                "BaseAmbientStreamManager.checkHaveElectricity",
                "Lua.LuaEventManager.triggerEvent(OnGameStart)",
                "Lua.LuaEventManager.triggerEvent(OnLoad)",
                "popman.PoolCaps.onLoadingFinished",
            ],
        )?;
        if h.flag("network.GameClient.client") {
            h.call("network.GameClient.sendPlayerConnect(_)")?;
            h.call("debug.DebugLog.log(Waiting for player-connect response from server)")?;
            while h.online_id() == -1 && h.flag("network.GameClient.connection") {
                h.sleep(10);
                h.call("network.GameClient.update")?;
            }

            h.call("iso.weather.ClimateManager.update")?;
            h.call("iso.LightingThread.GameLoadingUpdate")?;
        }

        if h.flag("network.GameClient.client") && h.flag("core.znet.SteamUtils.isSteamModeEnabled")
        {
            let connect = format!("+connect {}", h.server_address());
            h.rich_presence("In game", &connect);
        }

        calls(
            h,
            &[
                "iso.fboRenderChunk.FBORenderOcclusion.init",
                "ui.UIManager.setbFadeBeforeUI(false)",
                "ui.UIManager.FadeIn(0.3499999940395355)",
                "org.lwjglx.opengl.Display.addFocusGainedListener(_)",
                "org.lwjglx.opengl.Display.addFocusLostListener(_)",
            ],
        )
    }

    /// zombie.gameStates.IngameState.exit: the fade to black over the world, then every singleton of the played world
    /// stopped or reset and the game's data loaded again for the main menu.
    pub fn exit(&mut self, h: &mut impl IngameHost) -> Result<(), String> {
        exit_debug(h, "IngameState.exit 1")?;
        h.call("org.lwjglx.opengl.Display.removeFocusGainedListener(_)")?;
        h.call("org.lwjglx.opengl.Display.removeFocusLostListener(_)")?;
        if h.flag("core.znet.SteamUtils.isSteamModeEnabled") {
            h.rich_presence("", "");
        }

        h.call("ui.UIManager.useUiFbo=false")?;
        if h.flag("ui.FPSGraph.instance") {
            h.call("ui.FPSGraph.setVisible(false)")?;
        }

        h.call("ui.UIManager.updateBeforeFadeOut")?;
        h.call("BaseSoundManager.setMusicState(MainMenu)")?;
        let mut fader = ScreenFader::default();
        fader.start_fade_to_black();
        let use_ui_fbo = h.flag("ui.UIManager.useUiFbo");
        h.call("ui.UIManager.useUiFbo=false")?;
        exit_debug(h, "IngameState.exit 2")?;

        while fader.is_fading() {
            let mut clear = true;
            let mut n = 0;
            while n < h.num_players() {
                if h.has_player(n as usize) {
                    h.set_player_instance(n as usize);
                    h.set_camera_character(n as usize);
                    h.call("iso.sprite.IsoSprite.globalOffsetX=-1.0")?;
                    h.start_frame(n, clear);
                    h.call(&format!("iso.IsoCamera$FrameState.set({n})"))?;
                    h.call("iso.IsoWorld.render")?;
                    h.call(&format!("core.Core.EndFrame({n})"))?;
                    clear = false;
                }
                n += 1;
            }

            h.call("core.Core.RenderOffScreenBuffer")?;
            h.start_frame_ui();
            h.call("ui.UIManager.render")?;
            let now = h.current_time_millis();
            fader.update(now);
            h.render_fader(fader.get_alpha());
            h.call("core.Core.EndFrameUI")?;
            let alpha = float_to_string(fader.get_alpha());
            exit_debug(h, &format!("IngameState.exit 3 (alpha={alpha})"))?;
            if fader.is_fading() {
                h.sleep(33);
            }
        }

        h.call(&format!("ui.UIManager.useUiFbo={use_ui_fbo}"))?;
        exit_debug(h, "IngameState.exit 4")?;
        h.call("core.opengl.RenderThread.setWaitForRenderState(false)")?;
        h.call("core.SpriteRenderer.notifyRenderStateQueue")?;
        let time = h.current_time_millis();
        while h.flag("iso.WorldStreamer.isBusy") {
            h.sleep(1);
            if h.current_time_millis() - time > 6000 {
                exit_debug(h, "IngameState.exit 4A TIMEOUT")?;
                break;
            }
        }

        exit_debug(h, "IngameState.exit 5")?;
        calls(h, &EXIT_STOPS)?;
        h.call("iso.IsoPuddles.freeHMTextureBuffer")?;
        if h.flag("pathfind.nativeCode.PathfindNative.useNativeCode") {
            h.call("pathfind.nativeCode.PathfindNative.stop")?;
        } else {
            h.call("pathfind.PolygonalMap2.stop")?;
        }

        h.call("popman.animal.AnimalInstanceManager.stop")?;
        exit_debug(h, "IngameState.exit 6")?;
        for map in 0..h.chunk_maps() {
            let mut nx = 0;
            while nx < h.chunk_grid_width() * h.chunk_grid_width() {
                let width = h.chunk_grid_width();
                if let Some(chunk) = h.get_chunk(map, nx % width, nx / width) {
                    let refs = h.chunk_refs(chunk);
                    if let Some(at) = refs.iter().position(|&m| m == map) {
                        refs.remove(at);
                        if refs.is_empty() {
                            h.call(&format!("iso.IsoChunk.removeFromWorld {chunk}"))?;
                            h.call(&format!("iso.IsoChunk.doReuseGridsquares {chunk}"))?;
                        }
                    }
                }
                nx += 1;
            }
        }

        h.call("core.skinnedmodel.ModelManager.Reset")?;
        h.call("characters.IsoPlayer.Reset")?;
        h.call("ZombieSpawnRecorder.quit")?;
        exit_debug(h, "IngameState.exit 7")?;
        h.call("characters.IsoPlayer.numPlayers=1")?;
        h.call("core.textures.MultiTextureFBO2.destroy")?;
        calls(h, &EXIT_WORLD)?;
        if h.flag("savefile.PlayerDB.isAvailable") {
            h.call("savefile.PlayerDB.close")?;
        }

        calls(h, &EXIT_DEFINITIONS)?;
        h.call("popman.animal.HutchManager.clear")?;
        if h.flag("GameWindow.loadedAsClient") {
            h.call("worldMap.network.WorldMapClient.Reset")?;
        }

        calls(h, &EXIT_DATA)?;
        exit_debug(h, "IngameState.exit 9")?;
        h.call("ZomboidFileSystem.Reset")?;
        h.call("network.WarManager.clear")?;
        if !h.flag("core.Core.soundDisabled") && !h.flag("network.GameServer.server") {
            h.call("fmod.javafmod.FMOD_System_Update")?;
        }

        if let Err(e) = h.call("ZomboidFileSystem.init") {
            h.log_exception(&e);
        }

        h.call("core.Core.optionModsEnabled=true")?;
        exit_debug(h, "IngameState.exit 10")?;
        h.call("ZomboidFileSystem.loadMods(default)")?;
        h.call("ZomboidFileSystem.loadModPackFiles")?;
        h.call("core.Languages.init")?;
        h.call("core.Translator.loadFiles")?;
        exit_debug(h, "IngameState.exit 11")?;
        calls(
            h,
            &[
                "characters.skills.CustomPerks.init",
                "characters.skills.CustomPerks.initLua",
                "sandbox.CustomSandboxOptions.init",
                "sandbox.CustomSandboxOptions.initInstance(_)",
                "scripting.objects.ModRegistries.init",
            ],
        )?;
        if let Err(e) = h.call("scripting.ScriptManager.Load") {
            h.log_exception(&e);
        }

        calls(
            h,
            &[
                "spriteModel.SpriteModelManager.init",
                "core.skinnedmodel.ModelManager.initAnimationMeshes(true)",
                "core.skinnedmodel.ModelManager.loadModAnimations",
                "core.skinnedmodel.population.ClothingDecals.init",
                "core.skinnedmodel.population.BeardStyles.init",
                "core.skinnedmodel.population.HairStyles.init",
                "core.skinnedmodel.population.OutfitManager.init",
                "core.skinnedmodel.population.VoiceStyles.init",
                "tileDepth.TileGeometryManager.init",
                "tileDepth.TileDepthTextureAssignmentManager.init",
                "tileDepth.TileDepthTextureManager.init",
                "seams.SeamManager.init",
                "seating.SeatingManager.init",
            ],
        )?;
        exit_debug(h, "IngameState.exit 12")?;
        if let Err(e) = calls(h, &["ui.TextManager.Init", "Lua.LuaManager.LoadDirBase"]) {
            h.log_exception(&e);
        }

        h.call("ZomboidGlobals.Load")?;
        exit_debug(h, "IngameState.exit 13")?;
        h.call("Lua.LuaEventManager.triggerEvent(OnGameBoot)")?;
        h.call("BaseSoundManager.resumeSoundAndMusic")?;
        for i in 0..4 {
            if h.has_player(i) {
                h.call(&format!("players[{i}].dirtyRecalcGridStack=true"))?;
            }
        }

        h.call("core.opengl.RenderThread.setWaitForRenderState(true)")?;
        exit_debug(h, "IngameState.exit 14")
    }

    /// zombie.gameStates.IngameState.onDisplayFocusGained
    pub fn on_display_focus_gained(&self, h: &mut impl IngameHost) -> Result<(), String> {
        h.call("debug.DebugType.debugln(Display focus gained.)")
    }

    /// zombie.gameStates.IngameState.onDisplayFocusLost
    pub fn on_display_focus_lost(&self, h: &mut impl IngameHost) -> Result<(), String> {
        h.call("debug.DebugType.debugln(Display focus lost.)")?;
        if !h.flag("core.Core.exiting")
            && !h.flag("network.GameClient.client")
            && !h.flag("network.GameServer.server")
            && h.flag("core.Core.getOptionPauseOnFocusloss")
            && h.flag("GameWindow.isIngameState")
            && h.flag("characters.IsoPlayer.hasInstance")
            && !h.flag("characters.IsoPlayer.allPlayersDead")
            && h.flag("ui.SpeedControls.isReallyVisible")
        {
            h.call("ui.SpeedControls.SetCurrentGameSpeed(0)")?;
        }
        Ok(())
    }

    /// zombie.gameStates.IngameState.yield
    pub fn yield_(&self, h: &mut impl IngameHost) -> Result<(), String> {
        h.call("BaseSoundManager.setMusicState(PauseMenu)")
    }

    /// zombie.gameStates.IngameState.redirectState: the state `update` set, once; otherwise the main menu.
    pub fn redirect_state(&mut self) -> IngameRedirect {
        self.redirect.take().unwrap_or(IngameRedirect::MainScreen)
    }

    /// zombie.gameStates.IngameState.reenter
    pub fn reenter(&self, h: &mut impl IngameHost) -> Result<(), String> {
        h.call("BaseSoundManager.setMusicState(InGame)")
    }
}
