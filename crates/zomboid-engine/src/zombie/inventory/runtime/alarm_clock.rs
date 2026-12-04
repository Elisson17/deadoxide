//! zombie.inventory.types.AlarmClock and zombie.inventory.types.AlarmClockClothing: alarm state and serialization.
use crate::java::Random;
use crate::java_nio::{ByteBuffer, ByteBufferWriter};
use crate::zombie::core::random::rand_abstract::RandAbstract;

/// zombie.inventory.types.AlarmClock / AlarmClockClothing: the alarm fields.
#[derive(Clone, Debug)]
pub struct AlarmClockData {
    pub alarm_hour: i32,
    pub alarm_minutes: i32,
    pub alarm_set: bool,
    pub ring_sound: i64,
    pub ring_since: f64,
    pub force_dont_ring: i32,
    pub alarm_sound: Option<String>,
    pub sound_radius: i32,
    pub is_digital: bool,
}

impl AlarmClockData {
    /// zombie.inventory.types.AlarmClock: constructor defaults + `randomizeAlarm`.
    pub fn new_clock(
        display_name: &str,
        alarm_sound: Option<String>,
        sound_radius: i32,
        rand: &mut RandAbstract<Random>,
    ) -> Self {
        let is_digital = !display_name.contains("Classic");
        let alarm_hour = rand.next_range(0, 23);
        let alarm_minutes = (rand.next_range(0, 59) / 10) * 10;
        let alarm_set = rand.next(6) == 1;
        Self {
            alarm_hour,
            alarm_minutes,
            alarm_set,
            ring_sound: 0,
            ring_since: -1.0,
            force_dont_ring: -1,
            alarm_sound,
            sound_radius,
            is_digital,
        }
    }

    /// zombie.inventory.types.AlarmClockClothing: constructor defaults + `randomizeAlarm` (`Core.lastStand` false).
    pub fn new_clothing(
        full_type: &str,
        alarm_sound: Option<String>,
        sound_radius: i32,
        rand: &mut RandAbstract<Random>,
    ) -> Self {
        let is_digital = !full_type.contains("Classic");
        let (alarm_hour, alarm_minutes, alarm_set) = if is_digital {
            let h = rand.next_range(0, 23);
            let m = (rand.next_range(0, 59) / 10) * 10;
            let s = rand.next(15) == 1;
            (h, m, s)
        } else {
            (-1, -1, false)
        };
        Self {
            alarm_hour,
            alarm_minutes,
            alarm_set,
            ring_sound: 0,
            ring_since: -1.0,
            force_dont_ring: -1,
            alarm_sound,
            sound_radius,
            is_digital,
        }
    }

    /// zombie.inventory.types.AlarmClock.isRinging / AlarmClockClothing.isRinging
    pub fn is_ringing(&self) -> bool {
        self.ring_since >= 0.0
    }

    /// zombie.inventory.types.AlarmClock.save / AlarmClockClothing.save (after `super.save`).
    pub fn save(&self, w: &mut ByteBufferWriter) {
        w.put_int(self.alarm_hour);
        w.put_int(self.alarm_minutes);
        w.put(i8::from(self.alarm_set));
        w.put_float(self.ring_since as f32);
        w.put_int(self.force_dont_ring);
    }

    /// zombie.inventory.types.AlarmClock.load / AlarmClockClothing.load (after `super.load`).
    pub fn load(&mut self, b: &mut ByteBuffer, world_version: i32) -> Result<(), String> {
        self.alarm_hour = b.get_int()?;
        self.alarm_minutes = b.get_int()?;
        self.alarm_set = b.get()? != 0;
        self.ring_since = f64::from(b.get_float()?);
        if world_version >= 205 {
            self.force_dont_ring = b.get_int()?;
        }
        self.ring_sound = -1;
        Ok(())
    }
}
