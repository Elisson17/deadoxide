//! `zomboid-audio`: consumes `SoundEventSnapshot` events from `zomboid-game` and resolves FMOD
//! bank/FSB5 streams via `zomboid-engine::native::fmod`.
use zomboid_game::SoundEventSnapshot;

/// Audio backend state (headless/no-op until `cpal` playback is attached in Phase 4).
#[derive(Default)]
pub struct AudioEngine {
    pub played_count: u64,
    pub last_event: Option<String>,
}

impl AudioEngine {
    pub fn process_events(&mut self, events: &[SoundEventSnapshot]) {
        for ev in events {
            self.played_count += 1;
            self.last_event = Some(ev.event.clone());
        }
    }
}
