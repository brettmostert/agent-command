//! Daemon-backed Read Aloud state (`SpeechController`), matching
//! `app/Sources/AgentCommand/SpeechController.swift`.

use acmd_wire::SpeechState;

/// Tracks daemon speech capabilities, installation progress, client-side speaking item,
/// generation counter, and inline failure notice.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechController {
    pub state: SpeechState,
    /// Playback rate multiplier (`0.5..=2.0`), synced with daemon config (`speech.speed`).
    pub speed: f32,
    /// Item currently being read (`Some(0)` for ad-hoc/sample text, `Some(id)` for an Inbox item).
    pub speaking_item: Option<i64>,
    /// Failure message from the last Read Aloud attempt (shown in Status Bar / Inbox / Popup).
    pub failure: Option<String>,
    generation: u64,
    started: bool,
}

impl Default for SpeechController {
    fn default() -> Self {
        Self {
            state: SpeechState::default(),
            speed: 1.0,
            speaking_item: None,
            failure: None,
            generation: 0,
            started: false,
        }
    }
}

impl SpeechController {
    /// Updates from the latest `Snapshot.speech`.
    ///
    /// Returns `true` on the first snapshot if speech is enabled and needs auto-install.
    pub fn apply_state(&mut self, state: Option<SpeechState>) -> bool {
        if let Some(next) = state {
            self.state = next;
        }
        if !self.started {
            self.started = true;
            return self.is_enabled() && !self.state.installed && !self.is_installing();
        }
        false
    }

    /// True when this host platform can run `acmd-speech` (macOS Apple Silicon today).
    #[must_use]
    pub const fn is_supported(&self) -> bool {
        self.state.supported
    }

    /// True when speech is both supported and turned on (`speech.enabled`).
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.state.supported && self.state.enabled
    }

    /// True when Read Aloud is installed, enabled, and ready to speak immediately.
    #[must_use]
    pub const fn is_ready(&self) -> bool {
        self.state.supported && self.state.installed && self.state.enabled
    }

    /// True when a message is currently being read aloud.
    #[must_use]
    pub fn is_speaking(&self) -> bool {
        self.speaking_item.is_some() || self.state.speaking.unwrap_or(false)
    }

    /// True when the specific Inbox item `id` is currently being spoken.
    #[must_use]
    pub fn is_speaking_item(&self, id: i64) -> bool {
        self.speaking_item == Some(id)
    }

    /// True while speech model assets are downloading/installing.
    #[must_use]
    pub fn is_installing(&self) -> bool {
        self.state.installing.unwrap_or(false)
    }

    /// Marks `item_id` as actively speaking and returns the generation token to guard completion.
    pub fn begin_speaking(&mut self, item_id: i64) -> u64 {
        self.failure = None;
        self.generation = self.generation.wrapping_add(1);
        self.speaking_item = Some(item_id);
        self.generation
    }

    /// Completes a `speech.say` call if `token` still matches the active generation.
    pub fn finish_speaking(&mut self, token: u64, error: Option<String>) {
        if self.generation != token {
            return;
        }
        self.speaking_item = None;
        self.state.speaking = Some(false);
        if let Some(err) = error {
            self.failure = Some(err);
        }
    }

    /// Stops local playback tracking and clears failure; returns `true` if playback was active.
    pub fn stop_local(&mut self) -> bool {
        let was = self.is_speaking();
        self.failure = None;
        self.generation = self.generation.wrapping_add(1);
        self.speaking_item = None;
        self.state.speaking = Some(false);
        was
    }

    /// Records a user-facing Read Aloud failure message.
    pub fn fail(&mut self, reason: impl Into<String>) {
        self.failure = Some(reason.into());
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
        if let Some(err) = self.failure.as_deref().or(self.state.failure.as_deref()) {
            return format!("Speech error: {err}");
        }
        if self.is_installing() {
            let pct = self.state.progress.unwrap_or(0).clamp(0, 100);
            return format!("Setting up speech ({pct}%)…");
        }
        if !self.state.enabled {
            return "Speech off".to_string();
        }
        if !self.state.installed {
            return "Install Read Aloud".to_string();
        }
        if self.is_speaking() {
            return "Stop reading".to_string();
        }
        if let Some(voice) = &self.state.voice {
            return format!("Read aloud · {voice} ({:.1}×)", self.speed);
        }
        format!("Read aloud ({:.1}×)", self.speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_controller_gates_on_enabled_tracks_speaking_generation_and_auto_install() {
        let mut ctrl = SpeechController::default();
        assert!(!ctrl.is_supported());
        assert!(!ctrl.is_enabled());
        assert!(!ctrl.is_ready());

        // First snapshot with enabled + !installed requests auto-install once.
        assert!(ctrl.apply_state(Some(SpeechState {
            supported: true,
            enabled: true,
            installed: false,
            ..SpeechState::default()
        })));
        assert!(!ctrl.apply_state(Some(SpeechState {
            supported: true,
            enabled: true,
            installed: false,
            installing: Some(true),
            progress: Some(45),
            ..SpeechState::default()
        })));
        assert!(ctrl.status_label().contains("45%"));

        ctrl.apply_state(Some(SpeechState {
            supported: true,
            installed: true,
            enabled: true,
            voice: Some("af_heart".to_string()),
            ..SpeechState::default()
        }));
        assert!(ctrl.is_ready());

        let g1 = ctrl.begin_speaking(42);
        assert!(ctrl.is_speaking());
        assert!(ctrl.is_speaking_item(42));
        let g2 = ctrl.begin_speaking(99);
        // Stale completion ignored.
        ctrl.finish_speaking(g1, None);
        assert!(ctrl.is_speaking_item(99));
        ctrl.finish_speaking(g2, None);
        assert!(!ctrl.is_speaking());

        ctrl.set_speed(3.5);
        assert!((ctrl.speed - 2.0).abs() < f32::EPSILON);
    }
}
