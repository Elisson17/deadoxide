//! zombie.GameTime: the world clock and calendar, and `map_t.bin`, the save file that holds them together with the
//! climate (`IsoWorld.init` loads it before the meta grid).
use crate::java_nio::{read_string_stream, write_string_stream, ByteBuffer, ByteBufferWriter};
use crate::se::krka::kahlua::j2se::kahlua_table_impl::KahluaTable;
use crate::zombie::iso::map_meta::MetaSide;
use crate::zombie::iso::weather::climate_manager::ClimateManager;

/// The two names `GameTime.load` stores into `zombie.core.Core` (which is not ported): the poisonous berry and
/// mushroom item types of this world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CorePoisonous {
    pub poisonous_berry: Option<String>,
    pub poisonous_mushroom: Option<String>,
}

/// zombie.GameTime: the fields a save stores and the minute stamp derived from them.
#[derive(Clone, Debug, PartialEq)]
pub struct GameTime {
    pub time_of_day: f32,
    pub nights_survived: i32,
    pub multiplier: f32,
    pub last_time_of_day: f32,
    pub target_zombies: i32,
    pub day: i32,
    pub month: i32,
    pub year: i32,
    /// `startDay`, `startMonth`, `startYear`, `startTimeOfDay`: what `init` starts the clock from. No save holds them;
    /// SandboxOptions.applySettings sets them.
    pub start_day: i32,
    pub start_month: i32,
    pub start_year: i32,
    pub start_time_of_day: f32,
    pub helicopter_day1: i32,
    pub helicopter_time1_start: i32,
    pub helicopter_time1_end: i32,
    /// zombie.GameTime.table (`getModData`): null until made.
    pub table: Option<KahluaTable>,
    pub minutes_stamp: i64,
    /// The clock's speed: real minutes per game day (60 for a one-hour day; the field initialiser is 30).
    pub minutes_per_day: f32,
    pub fps_multiplier: f32,
    pub multiplier_bias: f32,
    pub per_object_multiplier: f32,
    pub view_dist_min: f32,
    pub view_dist_max: f32,
}

impl Default for GameTime {
    /// zombie.GameTime(): the field initialisers.
    fn default() -> Self {
        GameTime {
            time_of_day: 9.0,
            nights_survived: 0,
            multiplier: 1.0,
            last_time_of_day: 0.0,
            target_zombies: 750,
            day: 22,
            month: 7,
            year: 2012,
            start_day: 22,
            start_month: 7,
            start_year: 2012,
            start_time_of_day: 9.0,
            helicopter_day1: 0,
            helicopter_time1_start: 0,
            helicopter_time1_end: 0,
            table: None,
            minutes_stamp: 0,
            minutes_per_day: 30.0,
            fps_multiplier: 1.0,
            multiplier_bias: 1.0,
            per_object_multiplier: 1.0,
            view_dist_min: 19.0,
            view_dist_max: 42.0,
        }
    }
}

impl GameTime {
    /// zombie.GameTime.getWorldAgeHours: nights times 24 plus the hours since 7:00, in float.
    pub fn get_world_age_hours(&self) -> f64 {
        let mut elapsed_hours = self.nights_survived as f32 * 24.0;
        if self.time_of_day >= 7.0 {
            elapsed_hours += self.time_of_day - 7.0;
        } else {
            elapsed_hours += self.time_of_day + 17.0;
        }
        f64::from(elapsed_hours)
    }

    /// zombie.GameTime.getMinutes
    pub fn get_minutes(&self) -> i32 {
        ((self.time_of_day - self.time_of_day as i32 as f32) * 60.0) as i32
    }

    /// zombie.GameTime.getHour
    pub fn get_hour(&self) -> i32 {
        let sec = f64::from(self.time_of_day * 3600.0).floor();
        (sec / 3600.0).floor() as i32
    }

    /// zombie.GameTime.setMinutesStamp
    pub fn set_minutes_stamp(&mut self) {
        self.minutes_stamp = (self.get_world_age_hours() as i64)
            .wrapping_mul(60)
            .wrapping_add(i64::from(self.get_minutes()));
    }

    /// zombie.GameTime.init: the clock set to the start date and time, the first helicopter's day and hours drawn unless
    /// the `helicopter` sandbox option is 1 (never). `next(min, max)` is `Rand.Next(int, int)`, `next(0, max)` for
    /// `Rand.Next(int)`: both are one `nextInt(max - min)`.
    pub fn init(&mut self, helicopter: i32, next: &mut dyn FnMut(i32, i32) -> i32) {
        self.day = self.start_day;
        self.time_of_day = self.start_time_of_day;
        self.month = self.start_month;
        self.year = self.start_year;
        if helicopter != 1 {
            self.helicopter_day1 = next(6, 10);
            self.helicopter_time1_start = next(9, 19);
            self.helicopter_time1_end = self.helicopter_time1_start + next(0, 4) + 1;
        }
        self.set_minutes_stamp();
    }

    /// zombie.GameTime.getDayPlusOne
    pub fn get_day_plus_one(&self) -> i32 {
        self.day + 1
    }

    /// zombie.GameTime.getMultiplier on a dedicated server that is not fast-forwarding: multiplier, fps
    /// multiplier, bias, per-object multiplier and the debug slow-motion multiplier (1 unless a debug option sets
    /// it), times 0.8. The single-player sleeping branch (200 * 30 / lock FPS) is not modelled.
    pub fn get_multiplier(&self) -> f32 {
        let mut multiplier = 1.0f32;
        multiplier *= self.multiplier;
        multiplier *= self.fps_multiplier;
        multiplier *= self.multiplier_bias;
        multiplier *= self.per_object_multiplier;
        multiplier *= 1.0;
        multiplier * 0.8
    }

    /// zombie.GameTime.getTrueMultiplier
    pub fn get_true_multiplier(&self) -> f32 {
        self.multiplier * self.per_object_multiplier
    }

    /// zombie.GameTime.getTimeDelta: `getTimeDeltaFromMultiplier(getMultiplier())`.
    pub fn get_time_delta(&self) -> f32 {
        self.get_multiplier() / 0.8 / self.multiplier_bias / 60.0
    }

    /// zombie.GameTime.getGameWorldSecondsSinceLastUpdate: the time delta times the game seconds per real second.
    pub fn get_game_world_seconds_since_last_update(&self) -> f32 {
        let dif = 1440.0f32 / self.minutes_per_day;
        self.get_time_delta() * dif
    }

    /// zombie.GameTime.getThirtyFPSMultiplier
    pub fn get_thirty_fps_multiplier(&self) -> f32 {
        self.get_multiplier() / 1.6
    }

    /// zombie.GameTime.getInvMultiplier
    pub fn get_inv_multiplier(&self) -> f32 {
        1.0 / self.get_multiplier()
    }

    /// zombie.GameTime.getDeltaMinutesPerDay
    pub fn get_delta_minutes_per_day(&self) -> f32 {
        30.0 / self.minutes_per_day
    }

    /// zombie.GameTime.getUnmoddedMultiplier (no player asleep).
    pub fn get_unmodded_multiplier(&self) -> f32 {
        self.multiplier * self.fps_multiplier * self.per_object_multiplier
    }

    /// zombie.GameTime.getMultipliedSecondsSinceLastUpdate
    pub fn get_multiplied_seconds_since_last_update(&self) -> f32 {
        0.016666668 * self.get_unmodded_multiplier()
    }

    /// zombie.GameTime.daysInMonth: the Gregorian month length (leap years by GregorianCalendar.isLeapYear).
    pub fn days_in_month(&self, year: i32, month: i32) -> i32 {
        let mut days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let leap = if year > 1582 {
            year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
        } else {
            year % 4 == 0
        };
        days[1] += i32::from(leap);
        days[month as usize]
    }

    /// The clock part of zombie.GameTime.update on a dedicated server (not paused, no Last Stand, the debug
    /// freeze-time option off): the time of day moves by `1 / minutesPerDay / 60 * getMultiplier() / 2`, a night
    /// is counted when 7:00 is passed, midnight advances the calendar (advanceOneDay), the minute stamp is set.
    /// Returns true when the ten-minute mark changed (`now / 10 != minutesMod`), where the original runs
    /// ErosionMain.EveryTenMinutes and ClimateManager.updateEveryTenMins; `minutes_mod` is GameTime.minutesMod.
    /// The helicopter, gunfire, ambient and meta events of update (which draw from Rand) are not modelled.
    pub fn update_clock(&mut self, minutes_mod: &mut i32) -> bool {
        let last_time_of_day = self.time_of_day;
        let time = 1.0f32 / self.minutes_per_day / 60.0 * self.get_multiplier() / 2.0;
        self.time_of_day += time;
        if last_time_of_day <= 7.0 && self.time_of_day > 7.0 {
            self.nights_survived += 1;
        }
        if self.time_of_day >= 24.0 {
            self.time_of_day -= 24.0;
            self.advance_one_day();
        }
        self.set_minutes_stamp();
        let now = ((self.time_of_day - self.time_of_day as i32 as f32) * 60.0) as i32;
        if now / 10 != *minutes_mod {
            *minutes_mod = now / 10;
            return true;
        }
        false
    }

    /// zombie.GameTime.getRealworldSecondsSinceLastUpdate: `0.016666668F * fpsMultiplier`.
    pub fn get_realworld_seconds_since_last_update(&self) -> f32 {
        0.016_666_668f32 * self.fps_multiplier
    }

    /// zombie.GameTime.isEndlessDay
    pub fn is_endless_day(day_night_cycle: i32) -> bool {
        day_night_cycle == 2
    }

    /// zombie.GameTime.isEndlessNight
    pub fn is_endless_night(day_night_cycle: i32) -> bool {
        day_night_cycle == 3
    }

    /// zombie.GameTime.isDay
    pub fn is_day(&self, day_night_cycle: i32, dawn: f32, dusk: f32) -> bool {
        Self::is_endless_day(day_night_cycle)
            || (self.time_of_day >= dawn && self.time_of_day <= dusk)
    }

    /// zombie.GameTime.isNight
    pub fn is_night(&self, day_night_cycle: i32, dawn: f32, dusk: f32) -> bool {
        Self::is_endless_night(day_night_cycle) || !self.is_day(day_night_cycle, dawn, dusk)
    }

    /// zombie.GameTime.isZombieActivityPhase
    pub fn is_zombie_activity_phase(
        &self,
        active_only: i32,
        day_night_cycle: i32,
        dawn: f32,
        dusk: f32,
    ) -> bool {
        active_only == 1
            || (active_only == 2 && self.is_night(day_night_cycle, dawn, dusk))
            || (active_only == 3 && self.is_day(day_night_cycle, dawn, dusk))
    }

    /// zombie.GameTime.isZombieInactivityPhase
    pub fn is_zombie_inactivity_phase(
        &self,
        active_only: i32,
        day_night_cycle: i32,
        dawn: f32,
        dusk: f32,
    ) -> bool {
        !self.is_zombie_activity_phase(active_only, day_night_cycle, dawn, dusk)
    }

    /// zombie.GameTime.advanceOneDay
    pub fn advance_one_day(&mut self) {
        self.day += 1;
        if self.day >= self.days_in_month(self.year, self.month) {
            self.day = 0;
            self.month += 1;
            if self.month >= 12 {
                self.month = 0;
                self.year += 1;
            }
        }
    }

    /// zombie.GameTime.load(DataInputStream) over the bytes of `map_t.bin`: the world version from the "GMTM" header
    /// (without it, `savedWorldVersion`, or 253 when that is -1, and the data starts at byte 0), the clock and
    /// calendar, three unused values, the mod data table when its byte is 1 (loaded into the existing table without
    /// wiping it), the poisonous berry and mushroom (not on a client), the first helicopter day and hours, then
    /// `ClimateManager.load`, and the minute stamp. `Err` where the original throws; what was read before stays, as
    /// in the original, whose caller logs the exception.
    pub fn load(
        &mut self,
        data: &[u8],
        saved_world_version: i32,
        side: MetaSide,
        core: &mut CorePoisonous,
        climate: &mut ClimateManager,
        log: &mut Vec<String>,
    ) -> Result<(), String> {
        let mut input = ByteBuffer::wrap(data);
        let mut world_version = saved_world_version;
        if world_version == -1 {
            world_version = 253;
        }
        let magic = [input.get()?, input.get()?, input.get()?, input.get()?];
        if magic == [71, 77, 84, 77] {
            world_version = input.get_int()?;
        } else {
            input.set_position(0)?;
        }
        self.multiplier = input.get_float()?;
        self.nights_survived = input.get_int()?;
        self.target_zombies = input.get_int()?;
        self.last_time_of_day = input.get_float()?;
        self.time_of_day = input.get_float()?;
        self.day = input.get_int()?;
        self.month = input.get_int()?;
        self.year = input.get_int()?;
        input.get_float()?;
        input.get_float()?;
        input.get_int()?;
        if input.get()? == 1 {
            self.table
                .get_or_insert_with(KahluaTable::default)
                .load_stream(&mut input, world_version)?;
        }
        if side != MetaSide::Client {
            core.poisonous_berry = Some(read_string_stream(&mut input)?);
            core.poisonous_mushroom = Some(read_string_stream(&mut input)?);
        }
        self.helicopter_day1 = input.get_int()?;
        self.helicopter_time1_start = input.get_int()?;
        self.helicopter_time1_end = input.get_int()?;
        climate.load(&mut input, world_version, side, log)?;
        self.set_minutes_stamp();
        Ok(())
    }

    /// zombie.GameTime.save (DataOutputStream) prefix up to `ClimateManager.save`:
    /// writes `"GMTM"`, world version 253, clock/calendar, modData table via `save_stream`,
    /// poisonous berry/mushroom (non-client), and helicopter schedule.
    pub fn save_prefix(&self, w: &mut ByteBufferWriter, core: &CorePoisonous, side: MetaSide) {
        w.put_bytes(b"GMTM");
        w.put_int(253);
        w.put_float(self.multiplier);
        w.put_int(self.nights_survived);
        w.put_int(self.target_zombies);
        w.put_float(self.last_time_of_day);
        w.put_float(self.time_of_day);
        w.put_int(self.day);
        w.put_int(self.month);
        w.put_int(self.year);
        w.put_float(0.0);
        w.put_float(0.0);
        w.put_int(0);
        if let Some(t) = &self.table {
            w.put(1);
            t.save_stream(w);
        } else {
            w.put(0);
        }
        if side != MetaSide::Client {
            write_string_stream(w, core.poisonous_berry.as_deref());
            write_string_stream(w, core.poisonous_mushroom.as_deref());
        }
        w.put_int(self.helicopter_day1);
        w.put_int(self.helicopter_time1_start);
        w.put_int(self.helicopter_time1_end);
    }

    /// zombie.GameTime.save(DataOutputStream): clock prefix followed by ClimateManager.save.
    pub fn save_single_player(
        &self,
        core: &CorePoisonous,
        climate: &ClimateManager,
    ) -> Result<Vec<u8>, String> {
        let mut output = ByteBufferWriter::new();
        self.save_prefix(&mut output, core, MetaSide::SinglePlayer);
        climate.save_single_player(&mut output)?;
        Ok(output.bytes().to_vec())
    }
}

/// zombie.GameTime.AnimTimer: a countdown in thirtieths of a second of multiplied game time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimTimer {
    pub elapsed: f32,
    pub duration: f32,
    pub finished: bool,
    pub ticks: i32,
}

impl Default for AnimTimer {
    /// zombie.GameTime.AnimTimer(): finished.
    fn default() -> Self {
        AnimTimer {
            elapsed: 0.0,
            duration: 0.0,
            finished: true,
            ticks: 0,
        }
    }
}

impl AnimTimer {
    /// zombie.GameTime.AnimTimer.init
    pub fn init(&mut self, ticks: i32) {
        self.ticks = ticks;
        self.elapsed = 0.0;
        self.duration = ticks as f32 / 30.0;
        self.finished = false;
    }

    /// zombie.GameTime.AnimTimer.update
    pub fn update(&mut self, gt: &GameTime) {
        self.elapsed += gt.get_multiplied_seconds_since_last_update() * 60.0 / 30.0;
        if self.elapsed >= self.duration {
            self.elapsed = self.duration;
            self.finished = true;
        }
    }

    /// zombie.GameTime.AnimTimer.ratio
    pub fn ratio(&self) -> f32 {
        self.elapsed / self.duration
    }

    /// zombie.GameTime.AnimTimer.finished
    pub fn finished(&self) -> bool {
        self.finished
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 11:25 on the first day (no nights survived): 4.4 hours since 7:00, stamp 4 * 60 + 25.
    #[test]
    fn minute_stamp_counts_from_seven() {
        let mut t = GameTime {
            time_of_day: 11.42,
            ..GameTime::default()
        };
        t.set_minutes_stamp();
        assert_eq!(
            (t.get_hour(), t.get_minutes(), t.minutes_stamp),
            (11, 25, 265)
        );
        t.time_of_day = 3.5;
        t.nights_survived = 2;
        t.set_minutes_stamp();
        assert_eq!(t.minutes_stamp, (48 + 20) * 60 + 30);
    }

    #[test]
    fn game_time_save_load_prefix_roundtrip() {
        use crate::se::krka::kahlua::j2se::kahlua_table_impl::LuaValue;
        let mut table = KahluaTable::default();
        table.rawset(
            LuaValue::String("seed".to_string()),
            LuaValue::String("Rosewood".to_string()),
        );
        table.rawset(LuaValue::String("days".to_string()), LuaValue::Number(14.0));
        table.rawset(
            LuaValue::String("heli".to_string()),
            LuaValue::Boolean(true),
        );
        let orig = GameTime {
            time_of_day: 11.42,
            nights_survived: 3,
            multiplier: 1.0,
            last_time_of_day: 11.40,
            target_zombies: 900,
            day: 8,
            month: 6,
            year: 1993,
            helicopter_day1: 6,
            helicopter_time1_start: 9,
            helicopter_time1_end: 19,
            table: Some(table),
            ..GameTime::default()
        };
        let core = CorePoisonous {
            poisonous_berry: Some("Base.BerryGeneric1".to_string()),
            poisonous_mushroom: Some("Base.MushroomGeneric2".to_string()),
        };
        let mut w = ByteBufferWriter::new();
        orig.save_prefix(&mut w, &core, MetaSide::SinglePlayer);
        let bytes1 = w.bytes().to_vec();

        // Parse back the exact prefix fields and re-save to assert byte-for-byte identity.
        let mut b = ByteBuffer::wrap(&bytes1);
        assert_eq!(
            [
                b.get().unwrap(),
                b.get().unwrap(),
                b.get().unwrap(),
                b.get().unwrap()
            ],
            [71, 77, 84, 77]
        );
        let wv = b.get_int().unwrap();
        assert_eq!(wv, 253);
        // fields are evaluated in the written order, which is the stream order
        let mut loaded = GameTime {
            multiplier: b.get_float().unwrap(),
            nights_survived: b.get_int().unwrap(),
            target_zombies: b.get_int().unwrap(),
            last_time_of_day: b.get_float().unwrap(),
            time_of_day: b.get_float().unwrap(),
            day: b.get_int().unwrap(),
            month: b.get_int().unwrap(),
            year: b.get_int().unwrap(),
            ..Default::default()
        };
        let _ = (
            b.get_float().unwrap(),
            b.get_float().unwrap(),
            b.get_int().unwrap(),
        );
        assert_eq!(b.get().unwrap(), 1);
        loaded
            .table
            .get_or_insert_with(KahluaTable::default)
            .load_stream(&mut b, wv)
            .unwrap();
        let loaded_core = CorePoisonous {
            poisonous_berry: Some(read_string_stream(&mut b).unwrap()),
            poisonous_mushroom: Some(read_string_stream(&mut b).unwrap()),
        };
        loaded.helicopter_day1 = b.get_int().unwrap();
        loaded.helicopter_time1_start = b.get_int().unwrap();
        loaded.helicopter_time1_end = b.get_int().unwrap();
        assert_eq!(b.remaining(), 0);
        assert_eq!(loaded_core, core);
        assert_eq!(loaded.table, orig.table);
        let mut w2 = ByteBufferWriter::new();
        loaded.save_prefix(&mut w2, &loaded_core, MetaSide::SinglePlayer);
        assert_eq!(w2.bytes(), bytes1.as_slice());
    }
}
