//! Desktop presence tracking (`active` / `idle` after 180s / `background`) for `client.presence`.

use std::time::{Duration, Instant};

use acmd_wire::ClientPresence;

/// Seconds of inactivity before an active window reports `idle`.
pub const IDLE_THRESHOLD: Duration = Duration::from_secs(180);

/// Periodic heartbeat interval while connected.
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

/// Tracks window focus, idle time, and focused session to emit deduplicated `ClientPresence` updates.
#[derive(Debug, Clone)]
pub struct PresenceTracker {
    window_focused: bool,
    focused_session: Option<String>,
    last_activity: Instant,
    last_sent_at: Option<Instant>,
    last_sent: Option<ClientPresence>,
}

impl Default for PresenceTracker {
    fn default() -> Self {
        Self::new(Instant::now())
    }
}

impl PresenceTracker {
    /// Creates a new tracker initialized at `now`.
    #[must_use]
    pub fn new(now: Instant) -> Self {
        Self {
            window_focused: true,
            focused_session: None,
            last_activity: now,
            last_sent_at: None,
            last_sent: None,
        }
    }

    /// Records a user interaction (key press, click, scroll) at `now`.
    pub fn record_activity(&mut self, now: Instant) {
        self.last_activity = now;
    }

    /// Updates whether the desktop app window currently has OS focus.
    pub fn set_window_focused(&mut self, focused: bool, now: Instant) {
        self.window_focused = focused;
        if focused {
            self.last_activity = now;
        }
    }

    /// Updates the currently focused session ID.
    pub fn set_focused_session(&mut self, session_id: Option<String>) {
        self.focused_session = session_id;
    }

    /// Computes the current [`ClientPresence`] snapshot at `now`.
    #[must_use]
    pub fn current(&self, now: Instant) -> ClientPresence {
        let presence = if !self.window_focused {
            "background"
        } else if now.saturating_duration_since(self.last_activity) >= IDLE_THRESHOLD {
            "idle"
        } else {
            "active"
        };
        ClientPresence {
            presence: presence.to_string(),
            focus: self.focused_session.clone(),
        }
    }

    /// Returns `Some(ClientPresence)` when state changed or the 30 s heartbeat elapsed.
    pub fn poll_update(&mut self, now: Instant) -> Option<ClientPresence> {
        let next = self.current(now);
        let changed = self.last_sent.as_ref() != Some(&next);
        let heartbeat_due = self
            .last_sent_at
            .is_none_or(|t| now.saturating_duration_since(t) >= HEARTBEAT_INTERVAL);
        if changed || heartbeat_due {
            self.last_sent = Some(next.clone());
            self.last_sent_at = Some(now);
            Some(next)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_transitions_between_active_idle_and_background_with_heartbeats() {
        let t0 = Instant::now();
        let mut tracker = PresenceTracker::new(t0);
        tracker.set_focused_session(Some("s1".to_string()));

        // First poll emits immediately.
        let p0 = tracker.poll_update(t0);
        assert_eq!(
            p0,
            Some(ClientPresence {
                presence: "active".to_string(),
                focus: Some("s1".to_string()),
            })
        );

        // Within 30s without change -> None.
        assert_eq!(tracker.poll_update(t0 + Duration::from_secs(10)), None);

        // After 30s -> heartbeat emits.
        assert!(tracker.poll_update(t0 + Duration::from_secs(31)).is_some());

        // After 180s without activity -> transitions to idle.
        let p_idle = tracker.poll_update(t0 + Duration::from_secs(181));
        assert_eq!(p_idle.map(|p| p.presence), Some("idle".to_string()));

        // Window loses focus -> transitions immediately to background.
        tracker.set_window_focused(false, t0 + Duration::from_secs(182));
        let p_bg = tracker.poll_update(t0 + Duration::from_secs(182));
        assert_eq!(p_bg.map(|p| p.presence), Some("background".to_string()));

        // Window regains focus -> active again.
        tracker.set_window_focused(true, t0 + Duration::from_secs(185));
        let p_act = tracker.poll_update(t0 + Duration::from_secs(185));
        assert_eq!(p_act.map(|p| p.presence), Some("active".to_string()));
    }
}
