//! zombie.audio.MusicIntensityConfig / MusicIntensityEvents and zombie.audio.MusicThreatConfig / MusicThreatStatuses: what makes the
//! music of the game calm or tense.
use std::rc::Rc;

use crate::zombie::audio::music_intensity_config::Event;
use crate::zombie::audio::music_threat_config::Status;

/// zombie.audio.MusicIntensityEvent
#[derive(Clone, Debug, PartialEq)]
struct IntensityEvent {
    id: String,
    intensity: f32,
    duration_ms: i64,
    elapsed_ms: i64,
}

/// What MusicThreatStatuses.update reads of the player: IsoPlayer.stats' musicZombies* counters, the panic moodle, the
/// health.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ThreatFacts {
    pub panic_level: i32,
    pub health: f32,
    pub zombies_visible: i32,
    pub targeting_distant_not_moving: i32,
    pub targeting_nearby_not_moving: i32,
    pub targeting_distant_moving: i32,
    pub targeting_nearby_moving: i32,
}

/// The player's MusicIntensityEvents and MusicThreatStatuses, with the two configurations of the Lua files.
#[derive(Clone, Debug)]
pub struct MusicStatus {
    pub intensity_config: Vec<Rc<Event>>,
    pub threat_config: Vec<Rc<Status>>,
    events: Vec<IntensityEvent>,
    update_time_ms: i64,
    pub intensity: f32,
    pub threat: f32,
    facts: ThreatFacts,
}

impl Default for MusicStatus {
    fn default() -> Self {
        MusicStatus {
            intensity_config: Vec::new(),
            threat_config: Vec::new(),
            events: Vec::new(),
            update_time_ms: -1,
            intensity: 0.0,
            threat: 0.0,
            facts: ThreatFacts::default(),
        }
    }
}

/// Low, Medium or High of ParameterMusicIntensity and ParameterMusicThreat
fn level(intensity: f32) -> f32 {
    if intensity < 34.0 {
        0.0
    } else if intensity < 67.0 {
        1.0
    } else {
        2.0
    }
}

impl MusicStatus {
    /// IsoPlayer.triggerMusicIntensityEvent: MusicIntensityConfig.triggerEvent with MusicIntensityEvents.addEvent
    pub fn trigger(&mut self, id: &str) {
        let Some(c) = self.intensity_config.iter().find(|c| c.id == id) else {
            return;
        };
        if !c.multiple {
            if let Some(e) = self
                .events
                .iter_mut()
                .find(|e| e.id.eq_ignore_ascii_case(id))
            {
                e.elapsed_ms = 0;
                return;
            }
        }
        self.events.push(IntensityEvent {
            id: c.id.clone(),
            intensity: c.intensity,
            duration_ms: c.duration,
            elapsed_ms: 0,
        });
    }

    /// MusicIntensityEvents.update at `now_ms`, then MusicThreatStatuses.update
    pub fn update(&mut self, now_ms: i64, facts: ThreatFacts) {
        let elapsed = now_ms - self.update_time_ms;
        self.update_time_ms = now_ms;
        self.events.retain_mut(|e| {
            if e.duration_ms <= 0 && e.elapsed_ms > 0 {
                return false;
            }
            e.elapsed_ms += elapsed;
            !(e.duration_ms > 0 && e.elapsed_ms >= e.duration_ms)
        });
        let sum = self.events.iter().fold(50.0, |i, e| i + e.intensity);
        self.intensity = sum.clamp(0.0, 100.0);
        self.facts = facts;
        let share = |n: i32| (n as f32 / 100.0).clamp(0.0, 1.0);
        let statuses = [
            ("MoodlePanic", facts.panic_level as f32 / 4.0),
            ("PlayerHealth", 1.0 - facts.health),
            ("ZombiesVisible", share(facts.zombies_visible)),
            (
                "ZombiesTargeting.DistantNotMoving",
                share(facts.targeting_distant_not_moving),
            ),
            (
                "ZombiesTargeting.NearbyNotMoving",
                share(facts.targeting_nearby_not_moving),
            ),
            (
                "ZombiesTargeting.DistantMoving",
                share(facts.targeting_distant_moving),
            ),
            (
                "ZombiesTargeting.NearbyMoving",
                share(facts.targeting_nearby_moving),
            ),
        ];
        self.threat = statuses.iter().fold(0.0, |sum, (id, v)| {
            let config = self.threat_config.iter().find(|c| c.id == *id);
            sum + config.map_or(0.0, |c| {
                let over = c.intensity_override.get();
                c.intensity * if over.is_nan() { *v } else { over }
            })
        });
    }

    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    /// The values of the music parameters a living player decides: ParameterMusicIntensity, ParameterMusicThreat,
    /// ParameterMusicZombiesTargeting and ParameterMusicZombiesVisible.
    pub fn parameters(&self) -> [(&'static str, f32); 4] {
        let f = &self.facts;
        let targeting = f.targeting_distant_not_moving
            + f.targeting_nearby_not_moving
            + f.targeting_distant_moving
            + f.targeting_nearby_moving;
        [
            ("MusicIntensity", level(self.intensity)),
            ("MusicThreat", level(self.threat)),
            ("MusicZombiesTargeting", targeting.clamp(0, 50) as f32),
            ("MusicZombiesVisible", f.zombies_visible.clamp(0, 50) as f32),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_door_calms_the_music_for_its_duration() {
        let event = |id: &str, intensity, duration, multiple| {
            Rc::new(Event {
                id: id.into(),
                intensity,
                duration,
                multiple,
            })
        };
        let mut m = MusicStatus {
            intensity_config: vec![
                event("DoorOpen", -10.0, 30000, false),
                event("InsideBuilding", -40.0, -1, false),
                event("HopFence", 10.0, 30000, true),
            ],
            threat_config: vec![Rc::new(Status {
                id: "ZombiesTargeting.NearbyMoving".into(),
                intensity: 1000.0,
                intensity_override: std::cell::Cell::new(f32::NAN),
            })],
            ..MusicStatus::default()
        };
        m.update(1000, ThreatFacts::default());
        assert_eq!((m.intensity, m.parameters()[0].1), (50.0, 1.0));
        for id in [
            "DoorOpen",
            "DoorOpen",
            "HopFence",
            "HopFence",
            "InsideBuilding",
        ] {
            m.trigger(id);
        }
        m.update(1016, ThreatFacts::default());
        assert_eq!((m.intensity, m.parameters()[0].1), (20.0, 0.0));
        // the building is left: its event lives for one update
        m.update(1032, ThreatFacts::default());
        assert_eq!(m.intensity, 60.0);
        let near = ThreatFacts {
            targeting_nearby_moving: 7,
            health: 1.0,
            ..ThreatFacts::default()
        };
        m.update(31000, near);
        assert_eq!((m.intensity, m.threat.round()), (50.0, 70.0));
        assert_eq!(
            m.parameters()[1..3],
            [("MusicThreat", 2.0), ("MusicZombiesTargeting", 7.0)]
        );
    }
}
