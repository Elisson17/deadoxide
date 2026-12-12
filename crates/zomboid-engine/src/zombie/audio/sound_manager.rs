//! zombie.SoundManager (the music state bookkeeping only) and zombie.audio.parameters.ParameterMusicState.
//!
//! Ported: `SoundManager.setMusicState` and the `ParameterMusicState` it sets (`state`, `calculateCurrentValue`).
//! PLACEHOLDER: the FMOD global parameter itself. The port has no FMOD playback, so the label this parameter would
//! feed to FMOD Studio ("MusicState") is only kept, not played.

/// zombie.audio.parameters.ParameterMusicState.State (the `label` is the FMOD parameter value)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicState {
    MainMenu,
    Loading,
    InGame,
    PauseMenu,
    Tutorial,
}

impl MusicState {
    /// zombie.audio.parameters.ParameterMusicState.State.label
    pub fn label(self) -> i32 {
        match self {
            MusicState::MainMenu => 0,
            MusicState::Loading => 1,
            MusicState::InGame => 2,
            MusicState::PauseMenu => 3,
            MusicState::Tutorial => 4,
        }
    }
}

/// zombie.audio.parameters.ParameterMusicState (`state` starts as `State.MainMenu`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParameterMusicState {
    state: MusicState,
}

impl Default for ParameterMusicState {
    fn default() -> Self {
        ParameterMusicState {
            state: MusicState::MainMenu,
        }
    }
}

impl ParameterMusicState {
    /// zombie.audio.parameters.ParameterMusicState.calculateCurrentValue
    pub fn calculate_current_value(&self) -> f32 {
        self.state.label() as f32
    }

    /// zombie.audio.parameters.ParameterMusicState.setState
    pub fn set_state(&mut self, state: MusicState) {
        self.state = state;
    }

    pub fn state(&self) -> MusicState {
        self.state
    }
}

/// The part of zombie.SoundManager that `setMusicState` touches (`parameterMusicState`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SoundManager {
    pub parameter_music_state: ParameterMusicState,
}

impl SoundManager {
    /// zombie.SoundManager.setMusicState: the state name picks the ParameterMusicState state. An unknown name
    /// leaves it and gives back `DebugType.General.warn("unknown MusicState \"%s\"", stateName)`'s message.
    pub fn set_music_state(&mut self, state_name: &str) -> Option<String> {
        let state = match state_name {
            "MainMenu" => MusicState::MainMenu,
            "Loading" => MusicState::Loading,
            "InGame" => MusicState::InGame,
            "PauseMenu" => MusicState::PauseMenu,
            "Tutorial" => MusicState::Tutorial,
            _ => return Some(format!("unknown MusicState \"{state_name}\"")),
        };
        self.parameter_music_state.set_state(state);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values read from decompiled/zombie/audio/parameters/ParameterMusicState.java (State labels) and
    // SoundManager.setMusicState (switch cases).
    #[test]
    fn set_music_state_follows_the_java_switch() {
        let mut sm = SoundManager::default();
        assert_eq!(sm.parameter_music_state.calculate_current_value(), 0.0);
        for (name, label) in [
            ("Loading", 1.0),
            ("InGame", 2.0),
            ("PauseMenu", 3.0),
            ("Tutorial", 4.0),
            ("MainMenu", 0.0),
        ] {
            assert_eq!(sm.set_music_state(name), None);
            assert_eq!(sm.parameter_music_state.calculate_current_value(), label);
        }
        sm.set_music_state("Loading");
        assert_eq!(
            sm.set_music_state("loading").as_deref(),
            Some("unknown MusicState \"loading\"")
        );
        assert_eq!(sm.parameter_music_state.state(), MusicState::Loading);
    }
}
