//! The game's clock on the session: `GameTime.update` (game_time::update) over `GameTime.instance`, with the Lua's time
//! events, the erosion clock, the radio scripts and ClimateManager.instance. The world scene follows this clock and this
//! climate (`MenuSession::world_time`), and makes the sounds they ask for.
use std::rc::Rc;

use super::client_boot::MenuSession;
use super::exposed_game_time::{with_climate, with_game_time};
use crate::zombie::game_states::game_loading_state::GameLoadingHost;
use crate::zombie::game_time::{CorePoisonous, GameTime, GameTimeHost};
use crate::zombie::iso::weather::climate_manager::{ClimateEnv, ClimateManager};

/// A sound of `GameTime.update` that the world scene's AmbientStreamManager makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaSoundRequest {
    /// addRandomAmbient
    RandomAmbient,
    /// doGunEvent
    GunEvent,
}

/// What the world scene follows of the session's clock, after a frame.
#[derive(Clone, Debug)]
pub struct WorldTime {
    pub game_time: GameTime,
    pub climate: Rc<ClimateManager>,
    /// SpeedControls.getCurrentGameSpeed
    pub game_speed: i32,
    /// IsoPlayer.players[0].getHoursSurvived
    pub hours_survived: f64,
    /// ... isAsleep, getForceWakeUpTime and getLastHourSleeped
    pub asleep: bool,
    pub force_wake_up_time: f32,
    pub last_hour_sleeped: i32,
    /// The player breathes the air of a building with a running generator, without protection.
    pub toxic_air: bool,
    pub puddles: crate::zombie::iso::iso_puddles::PuddlesNow,
}

/// zombie.characters.IsoGameCharacter.isDead
pub(super) fn is_dead(p: &super::exposed_player::IsoPlayerObject) -> bool {
    let body = p.player.borrow().character.body_damage.overall_body_health;
    p.health.get() <= 0.0 || body <= 0.0
}

/// The session's `GameTimeHost`.
struct Clock<'a> {
    s: &'a mut MenuSession,
    meta_event: i32,
    helicopter: i32,
}

impl GameTimeHost for Clock<'_> {
    fn time<R>(&mut self, f: impl FnOnce(&mut GameTime) -> R) -> R {
        let mut r = None;
        with_game_time(&self.s.lm.statics, |g| r = Some(f(g)));
        // GameTime.instance is always one
        r.expect("GameTime.instance")
    }
    fn meta_event(&mut self) -> i32 {
        self.meta_event
    }
    fn helicopter_option(&mut self) -> i32 {
        self.helicopter
    }
    fn rand_next(&mut self, max: i32) -> i32 {
        GameLoadingHost::rand_next(self.s, max)
    }
    fn rand_next_range(&mut self, min: i32, max: i32) -> i32 {
        let client = self.s.lm.statics.state.client.borrow();
        client
            .as_ref()
            .map_or(min, |c| c.rand_standard.borrow_mut().next_range(min, max))
    }
    fn lock_fps(&mut self) -> i32 {
        self.s.frame_rate().0
    }
    fn is_game_paused(&mut self) -> bool {
        self.s.ui_flags().1
    }
    fn all_players_asleep(&mut self) -> bool {
        self.s.all_players_asleep()
    }
    fn add_random_ambient(&mut self) {
        self.s.meta_sounds.push(MetaSoundRequest::RandomAmbient);
    }
    fn do_gun_event(&mut self) {
        self.s.meta_sounds.push(MetaSoundRequest::GunEvent);
    }
    fn is_helicopter_active(&mut self) -> bool {
        self.s.world_load.helicopter.active
    }
    fn helicopter_pick_random_target(&mut self) {
        self.s.not_ported("iso.Helicopter.pickRandomTarget");
    }
    fn players_step(&mut self, time: f32) {
        let Some(p) = &self.s.world_load.player0 else {
            return;
        };
        if !is_dead(p) {
            p.player.borrow_mut().hours_survived += f64::from(time);
            self.s.sleep_step(time);
        }
    }
    fn dirty_recalc_grid_stack(&mut self) {
        // the world scene's cutaway follows its own changes: nothing here keeps the grid stack
    }
    /// ErosionMain.EveryTenMinutes. The save's `erosion.ini` is written as the original's writeFile does.
    fn erosion_every_ten_minutes(&mut self) {
        let time = self.s.game_time();
        let ini = {
            let mut erosion = self.s.lm.statics.state.erosion.borrow_mut();
            erosion.as_mut().map(|e| {
                e.main_timer_clock(&time);
                e.main_timer_write()
            })
        };
        if let Some(ini) = ini.filter(|_| self.s.has_save_folder()) {
            self.s.write_to_save("erosion.ini", ini.as_bytes());
        }
        // ClimateManager.season is ErosionMain's own object
        let season = {
            let erosion = self.s.lm.statics.state.erosion.borrow();
            erosion.as_ref().map(|e| e.season.clone())
        };
        if let Some(season) = season {
            self.climate(|c| c.season = season);
        }
    }
    fn climate_every_ten_mins(&mut self) {
        self.climate(ClimateManager::update_every_ten_mins);
    }
    fn radio_update_scripts(&mut self, hour: i32, minutes: i32) {
        self.s.radio_update_scripts(hour, minutes);
    }
    fn trigger_event(&mut self, name: &str) {
        let _ = self.s.ingame_event(&[name]);
    }
}

impl Clock<'_> {
    fn climate(&mut self, f: impl FnOnce(&mut ClimateManager)) {
        if let Err(e) = with_climate(&self.s.lm.statics, f) {
            self.s.ingame_errors.insert(e);
        }
    }
}

impl MenuSession {
    /// The game has a save folder (a preview has none)
    fn has_save_folder(&self) -> bool {
        !self
            .lm
            .statics
            .state
            .game
            .borrow()
            .game_save_world
            .is_empty()
            && !GameLoadingHost::cache_dir(self).is_empty()
    }

    /// zombie.radio.ZomboidRadio.UpdateScripts, with the save it writes.
    fn radio_update_scripts(&mut self, hour: i32, minutes: i32) {
        let Some(client) = self.lm.statics.state.client.borrow().clone() else {
            return;
        };
        let dir = GameLoadingHost::file_in_current_save(self, "radio").join("data");
        let file = dir.join("RADIO_SAVE.txt");
        let text = {
            let mut r = self.lm.statics.state.radio.borrow_mut();
            let mut rand = client.rand_standard.borrow_mut();
            r.radio
                .update_scripts(hour, minutes, &file.to_string_lossy(), &mut rand)
        };
        if let Some(text) = text.filter(|_| self.has_save_folder()) {
            self.write_radio_save(&dir, &text);
        }
    }

    /// zombie.radio.ZomboidRadio.update in single player. NOT PORTED: DistributeTransmission (the port's radios and
    /// televisions have no DeviceData that is switched on), and the player's own speech on a two-way radio.
    pub(super) fn radio_update(&mut self) {
        let multiplier = self.game_multiplier();
        let Some(client) = self.lm.statics.state.client.borrow().clone() else {
            return;
        };
        let sent = {
            let mut r = self.lm.statics.state.radio.borrow_mut();
            let mut rand = client.rand_standard.borrow_mut();
            r.radio.update(multiplier, &mut rand)
        };
        if !sent.is_empty() {
            self.not_ported("radio.ZomboidRadio.DistributeTransmission");
        }
    }

    fn sandbox_int(&mut self, name: &str, default: i32) -> i32 {
        super::exposed_methods::sandbox_options_instance(&self.lm.statics, &mut self.lm.thread)
            .ok()
            .and_then(|o| o.0.borrow().get_int(name))
            .unwrap_or(default)
    }

    /// zombie.GameTime.update
    pub(super) fn game_time_update(&mut self) {
        let meta_event = self.sandbox_int("MetaEvent", 2);
        let helicopter = self.sandbox_int("Helicopter", 1);
        crate::zombie::game_time::update(&mut Clock {
            s: self,
            meta_event,
            helicopter,
        });
    }

    /// zombie.characters.IsoPlayer.allPlayersAsleep of the one player
    pub(super) fn all_players_asleep(&self) -> bool {
        self.world_load
            .player0
            .as_ref()
            .is_some_and(|p| !is_dead(p) && p.player.borrow().character.asleep)
    }

    /// zombie.characters.IsoPlayer.allPlayersDead of the one player
    pub(super) fn all_players_dead(&self) -> bool {
        let p = self.world_load.player0.as_ref();
        p.is_none_or(|p| is_dead(p))
    }

    /// GameTime.getMultiplier
    pub(super) fn game_multiplier(&self) -> f32 {
        let (asleep, fps) = (self.all_players_asleep(), self.frame_rate().0);
        self.game_time().live_multiplier(asleep, fps)
    }

    /// What ClimateManager reads of the sandbox options, the graphics options and the network
    pub(super) fn climate_env(&mut self) -> Result<ClimateEnv, String> {
        let o =
            super::exposed_methods::sandbox_options_instance(&self.lm.statics, &mut self.lm.thread)
                .map_err(|e| format!("{e:?}"))?;
        let o = o.0.borrow();
        let int = |name: &str| {
            o.get_int(name)
                .ok_or_else(|| format!("no sandbox option {name}"))
        };
        Ok(ClimateEnv {
            server: false,
            client: false,
            debug: GameLoadingHost::debug(self),
            rain_modifier: int("Rain")?,
            climate_cycle: int("ClimateCycle")?,
            fog_cycle: int("FogCycle")?,
            day_night_cycle: int("DayNightCycle")?,
            fog_quality: self
                .lm
                .statics
                .state
                .performance_settings
                .borrow()
                .fog_quality,
            // the window has its weather shader and offscreen buffer (read by `update` only)
            weather_shader: true,
            no_players: false,
            disable_lightning_during_storms: false,
        })
    }

    /// zombie.iso.weather.ClimateManager.update
    pub(super) fn climate_update(&mut self) -> Result<(), String> {
        let env = self.climate_env()?;
        let client = self.lm.statics.state.client.borrow().clone();
        let Some(client) = client else {
            return Ok(());
        };
        let mut time = self.game_time();
        time.multiplier = {
            // getMultiplier of the frame, sleeping included
            let own = time.get_multiplier();
            let live = self.game_multiplier();
            if own > 0.0 {
                time.multiplier * (live / own)
            } else {
                time.multiplier
            }
        };
        with_climate(&self.lm.statics, |c| {
            c.update(&mut time, &env, &mut *client.rand_standard.borrow_mut());
        })?;
        // IsoWorld.update: IsoPuddles.getInstance().update(ClimateManager.getInstance())
        let (rain, temperature) = with_climate(&self.lm.statics, |c| {
            (c.get_rain_intensity(), c.get_temperature())
        })?;
        super::loading_host::iso_puddles(&self.lm.statics).update(
            rain,
            temperature,
            time.get_thirty_fps_multiplier(),
        );
        let instance = super::exposed_methods::singleton(
            &self.lm.statics,
            super::exposer::class_named(super::exposed_game_time::CLIMATE_MANAGER),
        );
        // the original fires it inside the update, before the values are calculated
        if with_climate(&self.lm.statics, |c| c.tick_is_climate_tick)? {
            if let Err(e) = self.fire("OnClimateTick", &[instance]) {
                self.ingame_errors.insert(e);
            }
        }
        // updateViewDistance writes GameTime's view distances
        with_game_time(&self.lm.statics, |g| {
            g.view_dist_min = time.view_dist_min;
            g.view_dist_max = time.view_dist_max;
        });
        Ok(())
    }

    /// The clock and the climate after the last frame, for the world scene; None outside a game. The thunder of the frame
    /// goes with it.
    pub fn world_time(&mut self) -> Option<WorldTime> {
        self.ingame.as_ref()?;
        let climate = with_climate(&self.lm.statics, |c| {
            let copy = c.clone();
            c.thunder_storm.local_thunder_events.clear();
            Rc::new(copy)
        })
        .ok()?;
        let game_speed = super::exposed_ui::ui_manager(&self.lm.statics)
            .borrow()
            .speed
            .current_speed;
        let multiplier = self.game_multiplier();
        let toxic_air = self.world_load.player0.clone().is_some_and(|p| {
            super::generator::toxic_air(&self.lm.statics, &p, multiplier).unwrap_or(false)
        });
        let puddles = {
            let (perf, _) = super::loading_host::puddles_settings(&self.lm.statics);
            super::loading_host::iso_puddles(&self.lm.statics).now(perf)
        };
        let player = self.world_load.player0.as_ref().map(|p| p.player.borrow());
        let sleeper = player.as_ref().map(|p| &p.character);
        Some(WorldTime {
            game_time: self.game_time(),
            climate,
            game_speed,
            hours_survived: player.as_ref().map_or(0.0, |p| p.hours_survived),
            asleep: sleeper.is_some_and(|c| c.asleep),
            force_wake_up_time: sleeper.map_or(-1.0, |c| c.force_wake_up_time),
            last_hour_sleeped: sleeper.map_or(0, |c| c.last_hour_sleeped),
            toxic_air,
            puddles,
        })
    }

    /// The bytes of `map_t.bin`: zombie.GameTime.save with the Lua's mod data and ClimateManager.save.
    pub(super) fn game_time_bytes(&mut self) -> Result<Vec<u8>, String> {
        let time = super::exposed_game_time::game_time_to_save(&self.lm.statics)?;
        let poisonous: CorePoisonous = self.world_load.poisonous.clone();
        with_climate(&self.lm.statics, |c| time.save_single_player(&poisonous, c))?
    }
}
