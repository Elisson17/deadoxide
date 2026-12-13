//! Desktop sound the original way: the game's own FMOD Studio (`fmod.dll`, `fmodstudio.dll` in the player's install)
//! playing the game's banks (`media/sound/banks/Desktop`), driven by the ported logic of zombie.SoundManager
//! (music) and zombie.characters.CharacterSoundEmitter / IsoPlayer.DoFootstepSound (footsteps).
//!
//! - The menu: SoundManager.updateMusic keeps the GameSound "MusicCombined" (clip event `Music/Main`) playing on
//!   the music emitter and feeds the global music parameters every update (`music_globals`, MusicState from the
//!   session's SoundManager).
//! - The world: every footstep event of the player plays "HumanFootstepsCombined" (`Character/Foley/Footsteps`) at the
//!   player's position with the player's FootstepMaterial, FootstepMaterial2, CharacterMovementSpeed and ShoeType,
//!   through the two footstep slots of CharacterSoundEmitter.playFootsteps.
//! - Volumes: the settings VCAs from options.ini (`settings_vca_volumes`), the event volume from the clip
//!   (`GameSoundClip.getEffectiveVolume`).
//!
//! `--mute` (or no FMOD) keeps all the logic and plays nothing. `--sound-log <file>` writes every started event with
//! its parameters, every global parameter change and every VCA volume (the evidence when nothing can be heard);
//! `--sound-wav <file>` sets FMOD's WAV writer output (FMOD_OUTPUTTYPE_WAVWRITER), so FMOD's own mix goes to that
//! file instead of the speakers.
//!
//! FMOD is reached through `libfmod` (safe API, no `unsafe` here); the import libraries are made from a name list at
//! build time and both DLLs are delay-loaded (build.rs), so a machine without the game's FMOD still starts. Only with
//! the cargo feature `fmod` (Windows), on by default (`--no-default-features` builds without it).

use std::io::Write as _;
use std::path::{Path, PathBuf};

use zomboid_engine::zombie::audio::footstep::{self, FootstepSlots, ListeningPlayer};
use zomboid_engine::zombie::audio::game_sound::GameSound;
use zomboid_engine::zombie::audio::sound_manager::{self, SoundManager, SoundOptions};
use zomboid_engine::zombie::core::core_options::CoreOptions;

/// One started event: what the backend was asked to play.
#[derive(Clone, Debug, PartialEq)]
pub struct StartedEvent {
    pub sound: String,
    pub event: String,
    pub volume: f32,
    pub pos: Option<(f32, f32, f32)>,
    pub params: Vec<(&'static str, f32)>,
}

/// The FMOD Studio calls the logic needs.
trait Backend {
    fn set_vca(&mut self, path: &str, volume: f32);
    fn set_global(&mut self, name: &str, value: f32);
    fn set_listener(&mut self, x: f32, y: f32, z: f32);
    /// Create, set parameters/3D/volume, start; 0 when the event does not exist.
    fn start(&mut self, ev: &StartedEvent) -> u64;
    fn is_playing(&mut self, inst: u64) -> bool;
    /// FMODSoundEmitter.restart, with the emitter's current 3D position and parameters (its tick sets them on every
    /// instance it holds).
    fn restart(&mut self, inst: u64, ev: &StartedEvent) -> bool;
    fn stop(&mut self, inst: u64);
    fn update(&mut self);
    /// What the mixer is doing (for `--sound-log`): the output type, the drivers and the channels playing.
    fn status(&mut self) -> String {
        String::new()
    }
}

/// The options.ini of the profile, read into the Core option fields (not written back).
pub fn read_sound_options(cache_dir: &Path) -> SoundOptions {
    let mut core = CoreOptions::new();
    let mut log = Vec::new();
    if let Ok(text) = std::fs::read_to_string(cache_dir.join("options.ini")) {
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let field = match name {
                "soundVolume" => "optionSoundVolume",
                "musicVolume" => "optionMusicVolume",
                "ambientVolume" => "optionAmbientVolume",
                "vehicleEngineVolume" => "optionVehicleEngineVolume",
                "musicLibrary" => "optionMusicLibrary",
                "musicActionStyle" => "optionMusicActionStyle",
                _ => continue,
            };
            core.get_mut(field).parse(value.trim(), &mut log);
        }
    }
    for l in log {
        eprintln!("options.ini: {l}");
    }
    SoundOptions::from_core(&core)
}

/// What the client keeps of the sound system.
pub struct Sound {
    backend: Option<Box<dyn Backend>>,
    log: Option<std::fs::File>,
    start: std::time::Instant,
    options: SoundOptions,
    /// GameSounds as the scripts define them (name -> sound), for the clip event and volume
    sounds: std::collections::HashMap<String, GameSound>,
    globals: Vec<(&'static str, f32)>,
    music_combined: u64,
    /// the last STATUS line's time in the log (ms since start)
    last_status_ms: u128,
    footsteps: FootstepSlots,
    /// SoundManager.allowMusic
    pub allow_music: bool,
    /// the menu session drives the music (its SoundManager); a world started without it uses `world_frame`
    pub menu_driven: bool,
    pub started: Vec<StartedEvent>,
}

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

impl Sound {
    /// FMODManager.init + GameWindow.init's volumes, from the command line (`--mute`, `--sound-log`, `--sound-wav`).
    pub fn from_args(root: &Path, cache_dir: &Path, args: &[String]) -> Sound {
        let mute = args.iter().any(|a| a == "--mute");
        let log = arg_value(args, "--sound-log").map(PathBuf::from);
        let wav = arg_value(args, "--sound-wav").map(PathBuf::from);
        Sound::new(root, cache_dir, mute, log.as_deref(), wav.as_deref())
    }

    pub fn new(
        root: &Path,
        cache_dir: &Path,
        mute: bool,
        log: Option<&Path>,
        wav: Option<&Path>,
    ) -> Sound {
        let options = read_sound_options(cache_dir);
        let log = log.and_then(|p| match std::fs::File::create(p) {
            Ok(f) => Some(f),
            Err(e) => {
                eprintln!("sound log {}: {e}", p.display());
                None
            }
        });
        let backend: Option<Box<dyn Backend>> = if mute { None } else { open_backend(root, wav) };
        let mut s = Sound {
            backend,
            log,
            start: std::time::Instant::now(),
            options,
            sounds: load_game_sounds(root),
            globals: Vec::new(),
            music_combined: 0,
            last_status_ms: 0,
            footsteps: FootstepSlots::default(),
            allow_music: true,
            menu_driven: false,
            started: Vec::new(),
        };
        s.line(&format!(
            "INIT backend={} mute={mute} options={:?}",
            if s.backend.is_some() { "fmod" } else { "none" },
            s.options
        ));
        for (path, v) in sound_manager::settings_vca_volumes(&s.options) {
            s.line(&format!("VCA {path} {v}"));
            if let Some(b) = &mut s.backend {
                b.set_vca(path, v);
            }
        }
        s
    }

    fn line(&mut self, l: &str) {
        if let Some(f) = &mut self.log {
            let t = self.start.elapsed().as_millis();
            let _ = writeln!(f, "{t} {l}");
        }
    }

    /// The clip `playSoundImpl` would play (`getRandomClip`: these two sounds have one clip) and its effective volume.
    fn clip(&self, name: &str) -> Option<(String, f32)> {
        let g = self.sounds.get(name)?;
        let c = g.clips.first()?;
        let event = c.event.clone()?;
        Some((event, c.get_effective_volume(g, false)))
    }

    fn start(&mut self, ev: StartedEvent) -> u64 {
        self.line(&format!(
            "START {} event:/{} volume={} pos={:?} params={:?}",
            ev.sound, ev.event, ev.volume, ev.pos, ev.params
        ));
        let inst = match &mut self.backend {
            Some(b) => b.start(&ev),
            None => 0,
        };
        self.started.push(ev);
        inst
    }

    /// SoundManager.Update -> updateMusic, once per frame: the global parameters (FMODParameterList.update sets a
    /// parameter when its value changed), MusicCombined kept playing, then FMOD's update.
    pub fn update_music(&mut self, sm: &SoundManager) {
        let globals = sound_manager::music_globals(sm, &self.options, self.allow_music);
        for (i, (name, v)) in globals.iter().enumerate() {
            if self.globals.get(i).map(|g| g.1) != Some(*v) {
                self.line(&format!("GLOBAL {name} {v}"));
                if let Some(b) = &mut self.backend {
                    b.set_global(name, *v);
                }
            }
        }
        self.globals = globals.to_vec();
        let playing = match &mut self.backend {
            Some(b) => b.is_playing(self.music_combined),
            None => self.music_combined != 0,
        };
        if !playing {
            if let Some((event, volume)) = self.clip(sound_manager::MUSIC_COMBINED) {
                self.music_combined = self.start(StartedEvent {
                    sound: sound_manager::MUSIC_COMBINED.into(),
                    event,
                    volume,
                    pos: None,
                    params: Vec::new(),
                });
                if self.backend.is_none() {
                    // the log keeps one start, as a playing instance would
                    self.music_combined = 1;
                }
            }
        }
        self.update();
    }

    /// FMODManager.tick's studio update.
    pub fn update(&mut self) {
        if let Some(b) = &mut self.backend {
            b.update();
        }
        // `--sound-log`: every 2 s, the mixer's state (the evidence that sound reaches the output device)
        let now = self.start.elapsed().as_millis();
        if self.log.is_some() && now >= self.last_status_ms + 2000 {
            self.last_status_ms = now;
            let st = self
                .backend
                .as_mut()
                .map(|b| b.status())
                .unwrap_or_default();
            self.line(&format!("STATUS {st}"));
        }
    }

    /// SoundListener.tick for player 0 at the player's position.
    pub fn set_listener(&mut self, x: f32, y: f32, z: f32) {
        if let Some(b) = &mut self.backend {
            b.set_listener(x, y, z);
        }
    }

    /// IsoPlayer.DoFootstepSound(type) -> CharacterSoundEmitter.playFootsteps("HumanFootstepsCombined"): the event
    /// starts with the player's FMOD parameters at the emitter's position (x, y, z; FMOD gets z * 3).
    pub fn player_footstep(&mut self, kind: &str, at: (f32, f32, f32), params: FootstepParams) {
        let Some((event, volume)) = self.clip(footstep::HUMAN_FOOTSTEPS_COMBINED) else {
            return;
        };
        let (movement, _) = footstep::player_footstep_movement(kind);
        let ev = StartedEvent {
            sound: footstep::HUMAN_FOOTSTEPS_COMBINED.into(),
            event,
            volume,
            pos: Some(at),
            params: vec![
                ("FootstepMaterial", params.material.label() as f32),
                ("FootstepMaterial2", params.material2.label() as f32),
                ("CharacterMovementSpeed", movement.label() as f32),
                ("ShoeType", params.shoe.label() as f32),
            ],
        };
        let mut slots = self.footsteps;
        let mut emitter = SlotEmitter { sound: self, ev };
        slots.play_footsteps(&mut emitter, footstep::HUMAN_FOOTSTEPS_COMBINED);
        self.footsteps = slots;
    }
}

thread_local! {
    /// The client's sound system (FMOD Studio is driven from the main thread only), set once by `init`.
    static SOUND: std::cell::RefCell<Option<Sound>> = const { std::cell::RefCell::new(None) };
    /// SoundManager of a world started without the menu session: the loading sets "InGame"
    static WORLD_MUSIC: std::cell::RefCell<SoundManager> = std::cell::RefCell::new({
        let mut sm = SoundManager::default();
        let _ = sm.set_music_state("InGame");
        sm
    });
}

/// Starts the sound system for this run (no effect after the first call).
pub fn init(root: &Path, cache_dir: &Path, args: &[String]) {
    SOUND.with(|s| {
        let mut s = s.borrow_mut();
        if s.is_none() {
            *s = Some(Sound::from_args(root, cache_dir, args));
        }
    });
}

/// Runs `f` on the sound system when `init` ran.
/// Releases the sound system (FMOD Studio's `release`, which also finalizes the WAV writer's header) before the
/// process exits; later calls of `with` find none.
pub fn shutdown() {
    let s = SOUND.with(|s| s.borrow_mut().take());
    drop(s);
}

pub fn with<R>(f: impl FnOnce(&mut Sound) -> R) -> Option<R> {
    SOUND.with(|s| s.borrow_mut().as_mut().map(f))
}

/// The world frame without a menu session: updateMusic with the InGame music state.
pub fn world_frame() {
    WORLD_MUSIC.with(|sm| {
        let sm = *sm.borrow();
        with(|s| {
            if !s.menu_driven {
                s.update_music(&sm);
            }
        });
    });
}

/// The player's footstep parameter values at the moment of the step.
#[derive(Clone, Copy, Debug)]
pub struct FootstepParams {
    pub material: footstep::FootstepMaterial,
    pub material2: footstep::FootstepMaterial2,
    pub shoe: footstep::ShoeType,
}

impl FootstepParams {
    /// ParameterFootstepMaterial / 2 of the player on square (x, y, z) of the scene, single player (one listener,
    /// the player alone in IsoPlayer.players). PLACEHOLDER: no snow (gridSquareIsSnow false) and no puddles (0): the
    /// client does not compute the snow grid or IsoPuddlesCompute yet.
    pub fn at(
        scene: &zomboid_scene::scene::Scene,
        x: i32,
        y: i32,
        z: i32,
        player_z: f32,
        shoe: footstep::ShoeType,
    ) -> FootstepParams {
        use zomboid_engine::zombie::iso::iso_grid_square::GetSquare as _;
        let Some(st) = scene.state.as_ref() else {
            return FootstepParams {
                material: footstep::FootstepMaterial::Concrete,
                material2: footstep::FootstepMaterial2::None,
                shoe,
            };
        };
        let sq = st.get_grid_square(x, y, z);
        let me = [Some(ListeningPlayer {
            is_character: true,
            z: player_z,
            deaf: false,
        })];
        let (material, err) = footstep::footstep_material(
            1,
            &me,
            player_z,
            sq,
            false,
            &st.world.sprites,
            &st.world.alias,
        );
        if let Some(e) = err {
            log::error!("{e}");
        }
        let material2 = footstep::footstep_material2(sq, 0.0, &st.world.sprites);
        FootstepParams {
            material,
            material2,
            shoe,
        }
    }
}

/// The footsteps FMODSoundEmitter of CharacterSoundEmitter over the backend.
struct SlotEmitter<'a> {
    sound: &'a mut Sound,
    ev: StartedEvent,
}

impl footstep::FootstepEmitter for SlotEmitter<'_> {
    fn is_playing(&mut self, inst: u64) -> bool {
        inst != 0
            && self
                .sound
                .backend
                .as_mut()
                .is_some_and(|b| b.is_playing(inst))
    }
    fn restart(&mut self, inst: u64) -> bool {
        let ev = &self.ev;
        self.sound.line(&format!(
            "RESTART {} event:/{} pos={:?} params={:?}",
            ev.sound, ev.event, ev.pos, ev.params
        ));
        self.sound
            .backend
            .as_mut()
            .is_some_and(|b| b.restart(inst, ev))
    }
    fn stop_sound_local(&mut self, inst: u64) {
        if let Some(b) = &mut self.sound.backend {
            b.stop(inst);
        }
    }
    fn play_sound_impl(&mut self, _file: &str) -> u64 {
        self.sound.start(self.ev.clone())
    }
}

/// ScriptManager's `sound` scripts as GameSounds.ScriptsLoaded registers them (scripts with clips), by name.
fn load_game_sounds(root: &Path) -> std::collections::HashMap<String, GameSound> {
    use zomboid_engine::zombie::scripting::script_manager::ScriptManager;
    let mut out = std::collections::HashMap::new();
    match ScriptManager::load(root) {
        Ok(sm) => {
            for s in &sm.sounds {
                let g = &s.game_sound;
                if let (Some(name), false) = (&g.name, g.clips.is_empty()) {
                    out.insert(name.clone(), g.clone());
                }
            }
        }
        Err(e) => eprintln!("sound scripts: {e}"),
    }
    out
}

#[cfg(all(feature = "fmod", windows))]
fn open_backend(root: &Path, wav: Option<&Path>) -> Option<Box<dyn Backend>> {
    match fmod_backend::Fmod::open(root, wav) {
        Ok(f) => Some(Box::new(f)),
        Err(e) => {
            eprintln!("sound: FMOD not available ({e}); running silent");
            None
        }
    }
}

#[cfg(not(all(feature = "fmod", windows)))]
fn open_backend(_root: &Path, _wav: Option<&Path>) -> Option<Box<dyn Backend>> {
    eprintln!("sound: built without the `fmod` feature; running silent");
    None
}

#[cfg(all(feature = "fmod", windows))]
mod fmod_backend {
    use super::{Backend, StartedEvent};
    use libfmod::{
        Attributes3d, EventInstance, OutputType, PlaybackState, StopMode, Studio, Vector,
    };
    use std::collections::HashMap;
    use std::path::Path;

    pub struct Fmod {
        studio: Studio,
        instances: HashMap<u64, EventInstance>,
        next: u64,
        /// the WAV writer's file name, alive while FMOD runs
        _wav: Option<std::ffi::CString>,
    }

    /// SoundListener.tick's orientation: forward = normalize(-1, -1, 0), up = (0, 0, 1); also used for the
    /// events (FMOD_Studio_EventInstance3D of the native shim gives only a position: its orientation is UNKNOWN).
    fn attributes(x: f32, y: f32, z: f32) -> Attributes3d {
        let f = std::f32::consts::FRAC_1_SQRT_2;
        Attributes3d {
            position: Vector { x, y, z },
            velocity: Vector {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            forward: Vector {
                x: -f,
                y: -f,
                z: 0.0,
            },
            up: Vector {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
        }
    }

    impl Fmod {
        /// fmod.fmod.FMODManager.init: create, (WAV writer output), init, 3D settings, the banks.
        pub fn open(root: &Path, wav: Option<&Path>) -> Result<Fmod, String> {
            for dll in ["fmod.dll", "fmodstudio.dll"] {
                if !root.join(dll).is_file() {
                    return Err(format!("no {dll} in {}", root.display()));
                }
            }
            // the delay-loaded DLLs are found through PATH: the game folder first
            let path = std::env::var_os("PATH").unwrap_or_default();
            let mut dirs = vec![root.to_path_buf()];
            dirs.extend(std::env::split_paths(&path));
            if let Ok(p) = std::env::join_paths(dirs) {
                std::env::set_var("PATH", p);
            }
            let studio = Studio::create().map_err(|e| format!("{e:?}"))?;
            let core = studio.get_core_system().map_err(|e| format!("{e:?}"))?;
            let mut wav_name = None;
            if let Some(w) = wav {
                core.set_output(OutputType::WavWriter)
                    .map_err(|e| format!("{e:?}"))?;
                wav_name = Some(
                    std::ffi::CString::new(w.to_string_lossy().as_bytes())
                        .map_err(|e| e.to_string())?,
                );
            }
            let extra = wav_name
                .as_ref()
                .map(|c| c.as_ptr() as *mut std::ffi::c_void);
            use zomboid_engine::zombie::audio::sound_manager as smod;
            studio
                .initialize(
                    smod::INIT_MAX_CHANNELS,
                    smod::INIT_STUDIO_FLAGS,
                    smod::INIT_FLAGS,
                    extra,
                )
                .map_err(|e| format!("{e:?}"))?;
            core.set_3d_settings(1.0, 1.0, 1.0)
                .map_err(|e| format!("{e:?}"))?;
            for bank in smod::BANKS {
                let p = root
                    .join("media/sound/banks/Desktop")
                    .join(format!("{bank}.bank"));
                if !p.is_file() {
                    continue;
                }
                if let Err(e) = studio.load_bank_file(&p.to_string_lossy(), 0u32) {
                    eprintln!("sound: bank {bank}: {e:?}");
                }
            }
            Ok(Fmod {
                studio,
                instances: HashMap::new(),
                next: 0,
                _wav: wav_name,
            })
        }
    }

    impl Backend for Fmod {
        fn set_vca(&mut self, path: &str, volume: f32) {
            if let Ok(v) = self.studio.get_vca(path) {
                let _ = v.set_volume(volume);
            }
        }
        fn set_global(&mut self, name: &str, value: f32) {
            let _ = self.studio.set_parameter_by_name(name, value, false);
        }
        fn set_listener(&mut self, x: f32, y: f32, z: f32) {
            let _ = self
                .studio
                .set_listener_attributes(0, attributes(x, y, z * 3.0), None);
        }
        fn start(&mut self, ev: &StartedEvent) -> u64 {
            let Ok(desc) = self.studio.get_event(&format!("event:/{}", ev.event)) else {
                return 0;
            };
            // SoundManager.DoMusic / FMODSoundEmitter: FMOD_Studio_LoadEventSampleData before the instance
            let _ = desc.load_sample_data();
            let Ok(inst) = desc.create_instance() else {
                return 0;
            };
            if let Some((x, y, z)) = ev.pos {
                let _ = inst.set_3d_attributes(attributes(x, y, z * 3.0));
            }
            let _ = inst.set_volume(ev.volume);
            for (name, v) in &ev.params {
                // FMODSoundEmitter.startEvent sets only the parameters the event has: FMOD refuses the others
                let _ = inst.set_parameter_by_name(name, *v, false);
            }
            if inst.start().is_err() {
                let _ = inst.release();
                return 0;
            }
            self.next += 1;
            self.instances.insert(self.next, inst);
            self.next
        }
        fn is_playing(&mut self, inst: u64) -> bool {
            let Some(i) = self.instances.get(&inst) else {
                return false;
            };
            match i.get_playback_state() {
                Ok(PlaybackState::Stopped) | Err(_) => {
                    // EventSound.tick: a stopped instance is released
                    let _ = i.release();
                    self.instances.remove(&inst);
                    false
                }
                Ok(_) => true,
            }
        }
        fn restart(&mut self, inst: u64, ev: &StartedEvent) -> bool {
            let Some(i) = self.instances.get(&inst) else {
                return false;
            };
            if let Some((x, y, z)) = ev.pos {
                let _ = i.set_3d_attributes(attributes(x, y, z * 3.0));
            }
            for (name, v) in &ev.params {
                let _ = i.set_parameter_by_name(name, *v, false);
            }
            i.start().is_ok()
        }
        fn stop(&mut self, inst: u64) {
            if let Some(i) = self.instances.remove(&inst) {
                let _ = i.stop(StopMode::AllowFadeout);
                let _ = i.release();
            }
        }
        fn update(&mut self) {
            let _ = self.studio.update();
        }
        fn status(&mut self) -> String {
            let Ok(core) = self.studio.get_core_system() else {
                return "no core system".into();
            };
            format!(
                "output={:?} drivers={:?} driver={:?} channels_playing={:?}",
                core.get_output(),
                core.get_num_drivers(),
                core.get_driver(),
                core.get_channels_playing()
            )
        }
    }

    impl Drop for Fmod {
        fn drop(&mut self) {
            let _ = self.studio.release();
        }
    }
}
