//! What the world around the player sounds like: the facts AmbientStreamManager, FMODAmbientWalls, ObjectAmbientEmitters,
//! TreeSoundManager and the music statuses of IsoPlayer read, taken from the scene, the climate and the simulation.
use zomboid_engine::java::Random;
use zomboid_engine::zombie::audio::ambient_stream_manager::AmbientFacts;
use zomboid_engine::zombie::audio::ambient_walls::AmbientWorld;
use zomboid_engine::zombie::audio::music_status::ThreatFacts;
use zomboid_engine::zombie::audio::object_ambient_emitters::Supplies;
use zomboid_engine::zombie::audio::player_sounds::PlayerSoundState;
use zomboid_engine::zombie::characters::iso_zombie::ZombieState;
use zomboid_engine::zombie::iso::weather::climate_manager::{
    FLOAT_FOG_INTENSITY, FLOAT_NIGHT_STRENGTH, FLOAT_WIND_INTENSITY,
};
use zomboid_engine::zombie::scripting::objects::moodle_type::MoodleType;
use zomboid_scene::scene::Scene;

use super::DesktopPlayer;

/// The state of the ambience between two ticks.
pub(crate) struct AmbienceState {
    /// The choices of ObjectAmbientEmitters: not the simulation's generator
    pick: Random,
    /// IsoPlayer.timeSinceLastStab and what the last update saw (Stats.lastNumVisibleZombies, lastVeryCloseZombies)
    time_since_last_stab: f32,
    last_visible: i32,
    last_very_close: i32,
}

impl Default for AmbienceState {
    fn default() -> Self {
        AmbienceState {
            pick: Random::new(42),
            time_since_last_stab: 0.0,
            last_visible: 0,
            last_very_close: 0,
        }
    }
}

/// `IsoPlayer.triggerMusicIntensityEvent(id)` of the local player
pub(crate) fn music_event(id: &str) {
    if let Some(h) = crate::sound::host() {
        h.ambience.borrow_mut().music.trigger(id);
    }
}

impl DesktopPlayer {
    /// The zombies the player sees, as IsoPlayer.updateLOS counts them for the music, and the fright of a zombie seen from
    /// near ("ZombieSurprisedPlayer"). PLACEHOLDER: "sees" is a free line between the squares; the view cone, the light
    /// and the head's square are not read. The volume of the fright is the option's default.
    fn seen_zombies(&mut self, scene: &Scene, s: &PlayerSoundState, scale: f32) -> ThreatFacts {
        let mut t = ThreatFacts {
            panic_level: self
                .controller
                .player
                .moodles
                .get_moodle_level(MoodleType::Panic),
            health: s.health,
            ..ThreatFacts::default()
        };
        let here = scene.current_square(s.x, s.y, s.z);
        let (mut visible, mut close) = (0, 0);
        for (_, z) in self.live_zombie_actors() {
            let m = &z.character.moving;
            let d = (m.x - s.x).hypot(m.y - s.y);
            let (Some(a), Some(b)) = (here, scene.current_square(m.x, m.y, m.z)) else {
                continue;
            };
            if z.is_dead() || d > 40.0 || a.2 != b.2 {
                continue;
            }
            if !scene.line_clear((a.0, a.1), (b.0, b.1), a.2) {
                continue;
            }
            t.zombies_visible += 1;
            visible += i32::from(d < 4.0);
            close += i32::from(d < 3.0);
            if !z.sp.target {
                continue;
            }
            let moving = matches!(
                z.current_state,
                Some(ZombieState::WalkToward | ZombieState::Lunge | ZombieState::PathFind)
            );
            *match (moving, d >= 10.0) {
                (false, true) => &mut t.targeting_distant_not_moving,
                (false, false) => &mut t.targeting_nearby_not_moving,
                (true, true) => &mut t.targeting_distant_moving,
                (true, false) => &mut t.targeting_nearby_moving,
            } += 1;
        }
        let st = &mut self.ambience;
        if !s.dead
            && close > 0
            && st.last_very_close == 0
            && visible > 0
            && st.last_visible == 0
            && st.time_since_last_stab >= 600.0
        {
            st.time_since_last_stab = 0.0;
            crate::sound::play_player("ZombieSurprisedPlayer");
        }
        if visible > 0 {
            st.time_since_last_stab = 0.0;
        }
        if st.time_since_last_stab < 600.0 {
            st.time_since_last_stab += scale;
        }
        st.last_visible = visible;
        st.last_very_close = close;
        t
    }

    /// The climate, the clock and the listener of AmbientStreamManager.update
    fn ambient_facts(&self, scene: &Scene, s: &PlayerSoundState) -> AmbientFacts {
        let mut f = AmbientFacts {
            hydro_power: self.combat.power_grid,
            camera_zoom: crate::sound::camera_zoom(),
            panic: self
                .controller
                .player
                .moodles
                .get_moodle_level(MoodleType::Panic) as f32
                / 4.0,
            hard_of_hearing: self.controller.player.has_trait("HardOfHearing"),
            deaf: s.deaf,
            x: s.x,
            y: s.y,
            z: s.z,
            square: scene.current_square(s.x, s.y, s.z),
            ..AmbientFacts::default()
        };
        if let Some(c) = &self.combat.climate {
            let m = &c.manager;
            let float = |id| m.get_climate_float(id).get_final_value();
            let season = m.get_season();
            f.fog = float(FLOAT_FOG_INTENSITY);
            f.wind = float(FLOAT_WIND_INTENSITY);
            f.rain = m.get_rain_intensity();
            f.snow = m.get_precipitation_intensity() - f.rain;
            f.temperature = m.get_temperature();
            f.season = m
                .current_day
                .is_some()
                .then(|| (season.get_season(), season.get_dawn(), season.get_dusk()));
            f.time_of_day = c.game_time.time_of_day;
            let w = &m.weather_period;
            f.thunder_storm = w.is_running && w.is_thunder_storm;
            f.tropical_storm = w.is_running && w.is_tropical_storm;
            f.blizzard = w.is_running && w.is_blizzard;
            // GameTime.getWorldAgeDaysSinceBegin < SandboxOptions.getWaterShutModifier
            let sandbox = self.assets.inventory_sandbox();
            let since_apo = sandbox.get_int("TimeSinceApo").unwrap_or(1);
            let days = c.game_time.get_world_age_hours() / 24.0 + f64::from((since_apo - 1) * 30);
            f.water_supply = days < f64::from(sandbox.get_int("WaterShutModifier").unwrap_or(14));
        }
        f
    }

    /// IngameState.updateInternal's ambience, before SoundManager.Update
    pub(super) fn update_ambience(&mut self, scene: &Scene, s: &PlayerSoundState, scale: f32) {
        let (Some(h), Some(st)) = (crate::sound::host(), scene.state.as_ref()) else {
            return;
        };
        let threat = self.seen_zombies(scene, s, scale);
        let facts = self.ambient_facts(scene, s);
        let now = crate::sound::now_ms();
        let world = AmbientWorld {
            squares: st,
            sprites: &st.world.sprites,
            meta: &st.world.meta_grid,
        };
        let mut ambience = h.ambience.borrow_mut();
        let am = &mut *ambience;
        // IsoPlayer.updateMusicIntensityEvents: `isInARoom`
        let in_room = facts
            .square
            .and_then(|q| scene.player_terrain(q))
            .is_some_and(|t| t.in_room);
        if in_room {
            am.music.trigger("InsideBuilding");
        }
        am.music.update(now, threat);
        let mut a = h.system.borrow_mut();
        let deaf = s.deaf || facts.square.is_none();
        // FMODParameterUtils.getClosestListenerDistanceSquared
        let distance = |x: f32, y: f32, z: f32| {
            if deaf {
                return f32::MAX;
            }
            let dz = (s.z - z) * 3.0;
            (s.x - x).powi(2) + (s.y - y).powi(2) + dz * dz
        };
        if s.is_player_moving {
            // IsoMovingObject.getGlobalMovementMod: the bushes on the way
            let pos = self.collision.position();
            if let Some(v) = scene.player_vegetation_contact(pos, [0.0, 0.0]) {
                v.current.into_iter().for_each(|q| am.trees.add_square(q));
            }
        }
        am.trees.update(&mut a, now, distance);
        let inside = am.manager.is_parameter_inside_true();
        am.walls.update(
            &mut a,
            &world,
            &mut am.manager.flood_fill,
            inside,
            facts.square,
            distance,
        );
        // GameTime.getNight
        let night = self.combat.climate.as_ref().map_or(0.0, |c| {
            c.manager
                .get_climate_float(FLOAT_NIGHT_STRENGTH)
                .get_final_value()
        });
        let supplies = Supplies {
            grid_power: facts.hydro_power,
            water: facts.water_supply,
            night,
        };
        let pick = &mut self.ambience.pick;
        am.objects.update(
            &mut a,
            &world,
            &st.world.alias,
            supplies,
            (s.x, s.y),
            &mut |n| pick.next_int_bound(n),
            distance,
        );
        let values = am.manager.values(&world, &facts);
        am.frame = Some((values, facts));
    }
}
