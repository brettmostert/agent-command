//! Daemon-backed Read Aloud state (`SpeechController`), gated on `Snapshot.speech.supported`.

use acmd_wire::SpeechState;

/// Tracks daemon speech capabilities, installation progress, and playback status.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechController {
    pub state: SpeechState,
    /// Playback rate multiplier (`0.5..=2.0`), synced with local prefs / daemon config.
    pub speed: f32,
}

impl Default for SpeechController {
    fn default() -> Self {
        Self {
            state: SpeechState::default(),
            speed: 1.0,
        }
    }
}

impl SpeechController {
    /// Updates from the latest `Snapshot.speech`.
    pub fn apply_state(&mut self, state: Option<SpeechState>) {
        self.state = state.unwrap_or_default();
    }

    /// True when the host platform supports `acmd-speech` (macOS Apple Silicon today).
    #[must_use]
    pub const fn is_supported(&self) -> bool {
        self.state.supported
    }

    /// True when Read Aloud is ready to speak immediately.
    #[must_use]
    pub const fn is_ready(&self) -> bool {
        self.state.supported && self.state.installed && self.state.enabled
    }

    /// True when the speech engine is currently speaking.
    #[must_use]
    pub fn is_speaking(&self) -> bool {
        self.state.speaking.unwrap_or(false)
    }

    /// True while speech model assets are downloading/installing.
    #[must_use]
    pub fn is_installing(&self) -> bool {
        self.state.installing.unwrap_or(false)
    }

    /// Sets speed clamped to `0.5..=2.0`.
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(0.5, 2.0);
    }

    /// Short human-readable label for status badges and buttons.
    #[must_use]
    pub fn status_label(&self) -> String {
        if !self.state.supported {
            return "Unavailable on this platform".to_string();
        }
        if let Some(err) = &self.state.failure {
            return format!("Speech error: {err}");
        }
        if self.is_installing() {
            let pct = self.state.progress.unwrap_or(0).clamp(0, 100);
            return format!("Installing speech ({pct}%)…");
        }
        if !self.state.installed {
            return "Install Read Aloud".to_string();
        }
        if self.is_speaking() {
            return "Speaking…".to_string();
        }
        if let Some(voice) = &self.state.voice {
            return format!("Read Aloud · {voice} ({:.1}×)", self.speed);
        }
        format!("Read Aloud ({:.1}×)", self.speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_controller_gates_on_supported_and_tracks_install_progress() {
        let mut ctrl = SpeechController::default();
        assert!(!ctrl.is_supported());
        assert!(!ctrl.is_ready());

        ctrl.apply_state(Some(SpeechState {
            supported: true,
            installed: false,
            installing: Some(true),
            progress: Some(45),
            ..SpeechState::default()
        }));
        assert!(ctrl.is_supported());
        assert!(!ctrl.is_ready());
        assert!(ctrl.status_label().contains("45%"));

        ctrl.apply_state(Some(SpeechState {
            supported: true,
            installed: true,
            enabled: true,
            speaking: Some(true),
            voice: Some("af_heart".to_string()),
            ..SpeechState::default()
        }));
        assert!(ctrl.is_ready());
        assert!(ctrl.is_speaking());
        assert_eq!(ctrl.status_label(), "Speaking…");

        ctrl.set_speed(3.5);
        assert!((ctrl.speed - 2.0).abs() < f32::EPSILON);
    }
}
