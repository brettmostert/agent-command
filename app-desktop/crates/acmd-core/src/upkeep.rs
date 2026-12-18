//! Upkeep models: first-launch Onboarding (`setup.offer` / `setup.refresh`),
//! Release Notes auto-popup, Bug Report / Feature Request modal,
//! Health Warnings filtering, and `acmd` version-skew upgrade state.

use acmd_wire::{Health, ReportPage};
use serde::{Deserialize, Serialize};

/// Health IDs reserved for first-launch / quiet setup instead of user-facing warnings.
pub const HEALTH_SETUP_OFFER: &str = "setup.offer";
pub const HEALTH_SETUP_REFRESH: &str = "setup.refresh";
/// Health ID emitted when the running `acmd` daemon is older than the desktop UI.
pub const HEALTH_ACMD_OLDER: &str = "acmd.older_than_app";

/// One entry in a release's changelog (matches `acmd release-notes --json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseChange {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub pr: Option<u64>,
    #[serde(default)]
    pub url: Option<String>,
}

impl ReleaseChange {
    #[must_use]
    pub fn link_title(&self) -> Option<String> {
        self.url.as_ref()?;
        Some(match self.pr {
            Some(n) => format!("#{n}"),
            None => "commit".to_string(),
        })
    }
}

/// One version's release notes bundled at build time (`release-notes.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseEntry {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub breaking: Vec<ReleaseChange>,
    #[serde(default)]
    pub changes: Vec<ReleaseChange>,
}

impl ReleaseEntry {
    /// Groups changes in display order: Features, Fixes, Performance, Reverts.
    #[must_use]
    pub fn sections(&self) -> Vec<(&'static str, Vec<&ReleaseChange>)> {
        const KINDS: &[(&str, &str)] = &[
            ("feature", "Features"),
            ("fix", "Fixes"),
            ("performance", "Performance"),
            ("revert", "Reverts"),
        ];
        KINDS
            .iter()
            .filter_map(|&(kind, title)| {
                let items: Vec<&ReleaseChange> =
                    self.changes.iter().filter(|c| c.kind == kind).collect();
                if items.is_empty() {
                    None
                } else {
                    Some((title, items))
                }
            })
            .collect()
    }
}

/// State for the Release Notes modal.
#[derive(Debug, Clone, Default)]
pub struct ReleaseNotesState {
    pub releases: Vec<ReleaseEntry>,
    pub new_releases: Vec<ReleaseEntry>,
    pub after_update: bool,
    pub dont_show_again: bool,
}

impl ReleaseNotesState {
    /// Evaluates whether release notes should open automatically on launch.
    ///
    /// Returns `(should_open, updated_last_seen_version)` matching `ReleaseNotes.swift`:
    /// - Dev builds (not `X.Y.Z`) never auto-open.
    /// - Fresh installs (`last_seen == None && !ran_before`) record the current version quietly.
    /// - Updates open once when `show_after_updates` is enabled.
    pub fn evaluate_launch(
        &mut self,
        app_version: &str,
        ran_before: bool,
        last_seen: Option<&str>,
        show_after_updates: bool,
    ) -> (bool, Option<String>) {
        if !is_release_version(app_version) {
            return (false, None);
        }
        let valid_seen = last_seen.filter(|s| is_release_version(s));
        if valid_seen.is_none() && !ran_before {
            return (false, Some(app_version.to_string()));
        }
        if let Some(seen) = valid_seen
            && compare_semver(app_version, seen) != std::cmp::Ordering::Greater
        {
            return (false, None);
        }
        if !show_after_updates {
            return (false, Some(app_version.to_string()));
        }
        self.new_releases = self
            .releases
            .iter()
            .filter(|r| {
                if compare_semver(&r.version, app_version) == std::cmp::Ordering::Greater {
                    return false;
                }
                match valid_seen {
                    Some(seen) => compare_semver(&r.version, seen) == std::cmp::Ordering::Greater,
                    None => r.version == app_version,
                }
            })
            .cloned()
            .collect();
        self.after_update = true;
        self.dont_show_again = true;
        (true, None)
    }

    /// Returns versions older than `self.new_releases`.
    #[must_use]
    pub fn older_releases(&self) -> Vec<&ReleaseEntry> {
        self.releases
            .iter()
            .filter(|r| !self.new_releases.iter().any(|n| n.version == r.version))
            .collect()
    }
}

/// True for exact `X.Y.Z` release versions (false for dev/dirty versions).
#[must_use]
pub fn is_release_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Compares dotted numeric versions (`"0.104.0"` > `"0.99.9"`).
#[must_use]
pub fn compare_semver(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |s: &str| -> Vec<u64> {
        s.split('.')
            .map(|p| {
                let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
                digits.parse::<u64>().unwrap_or(0)
            })
            .collect()
    };
    let pa = parse(a);
    let pb = parse(b);
    let len = pa.len().max(pb.len());
    for i in 0..len {
        let va = pa.get(i).copied().unwrap_or(0);
        let vb = pb.get(i).copied().unwrap_or(0);
        match va.cmp(&vb) {
            std::cmp::Ordering::Equal => {}
            ord => return ord,
        }
    }
    std::cmp::Ordering::Equal
}

/// First-launch onboarding state driven by `setup.offer` and `setup.refresh`.
#[derive(Debug, Clone, Default)]
pub struct OnboardingState {
    pub offered: bool,
    pub running: bool,
    pub done: bool,
    pub output: String,
    pub error: Option<String>,
    pub quiet_refresh_triggered: bool,
}

/// Kind of user feedback report (`report.details` / `report.page`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReportKind {
    #[default]
    Bug,
    Feature,
}

impl ReportKind {
    #[must_use]
    pub const fn wire_kind(self) -> &'static str {
        match self {
            Self::Bug => "bug",
            Self::Feature => "feature",
        }
    }

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Bug => "Report a Bug",
            Self::Feature => "Request a Feature",
        }
    }

    #[must_use]
    pub const fn prompt_label(self) -> &'static str {
        match self {
            Self::Bug => "What happened, and what did you expect?",
            Self::Feature => "What would you like, and why?",
        }
    }
}

/// Draft state for the Bug Report / Feature Request modal.
#[derive(Debug, Clone)]
pub struct ReportDraft {
    pub kind: ReportKind,
    pub title: String,
    pub description: String,
    pub details: Option<String>,
    pub include_log: bool,
    pub opening: bool,
    pub error: Option<String>,
    pub page: Option<ReportPage>,
}

impl Default for ReportDraft {
    fn default() -> Self {
        Self {
            kind: ReportKind::Bug,
            title: String::new(),
            description: String::new(),
            details: None,
            include_log: true,
            opening: false,
            error: None,
            page: None,
        }
    }
}

impl ReportDraft {
    #[must_use]
    pub fn can_send(&self) -> bool {
        !self.opening
            && self.details.is_some()
            && !self.title.trim().is_empty()
            && !self.description.trim().is_empty()
    }

    #[must_use]
    pub fn shown_details(&self) -> String {
        let Some(details) = &self.details else {
            return "Reading install details…".to_string();
        };
        if self.kind == ReportKind::Bug && self.include_log {
            return details.clone();
        }
        details.lines().next().unwrap_or(details).to_string()
    }

    #[must_use]
    pub fn body(&self) -> String {
        format!(
            "{}\n\n---\n\n{}",
            self.description.trim(),
            self.shown_details()
        )
    }
}

/// State of automatic or guided `acmd` version-skew upgrades.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AcmdUpgradeState {
    #[default]
    Idle,
    Upgrading,
    Upgraded(String),
    ManualRequired(String),
    Failed(String),
}

/// Filtered user-visible health warnings derived from `Snapshot.health`.
#[must_use]
pub fn visible_health_warnings(
    health: &[Health],
    dismissed: &[String],
    upgrade: &AcmdUpgradeState,
) -> Vec<Health> {
    health
        .iter()
        .filter(|h| {
            h.id != HEALTH_SETUP_OFFER
                && h.id != HEALTH_SETUP_REFRESH
                && !dismissed.iter().any(|d| d == &h.id)
                && !(h.id == HEALTH_ACMD_OLDER && *upgrade == AcmdUpgradeState::Upgrading)
        })
        .cloned()
        .map(|mut h| {
            if h.id == HEALTH_ACMD_OLDER {
                match upgrade {
                    AcmdUpgradeState::Upgraded(ver) => {
                        h.detail = Some(format!(
                            "Upgraded acmd to {ver}. The daemon restarts on it within a minute."
                        ));
                    }
                    AcmdUpgradeState::ManualRequired(cmd) => {
                        let base = h.detail.unwrap_or_default();
                        h.detail = Some(format!("{base}\n\nUpgrade with: {cmd}"));
                    }
                    AcmdUpgradeState::Failed(reason) => {
                        let base = h.detail.unwrap_or_default();
                        h.detail = Some(format!("{base}\n\nAutomatic upgrade failed: {reason}"));
                    }
                    AcmdUpgradeState::Idle | AcmdUpgradeState::Upgrading => {}
                }
            }
            h
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_notes_follow_fresh_install_update_and_dev_rules() {
        let releases = vec![
            ReleaseEntry {
                version: "0.105.0".to_string(),
                date: "2026-12-18".to_string(),
                changes: vec![ReleaseChange {
                    kind: "feature".to_string(),
                    text: "Cross-platform desktop UI".to_string(),
                    pr: Some(333),
                    url: Some("https://example.com/pr/333".to_string()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            ReleaseEntry {
                version: "0.104.0".to_string(),
                date: "2026-12-10".to_string(),
                ..Default::default()
            },
        ];

        let mut rn = ReleaseNotesState {
            releases: releases.clone(),
            ..Default::default()
        };
        // Dev build never pops up.
        assert_eq!(
            rn.evaluate_launch("0.105.0-dev", true, Some("0.104.0"), true),
            (false, None)
        );
        // Fresh install records version quietly.
        assert_eq!(
            rn.evaluate_launch("0.105.0", false, None, true),
            (false, Some("0.105.0".to_string()))
        );
        // Update from 0.104.0 -> 0.105.0 opens and isolates new release.
        assert_eq!(
            rn.evaluate_launch("0.105.0", true, Some("0.104.0"), true),
            (true, None)
        );
        assert_eq!(rn.new_releases.len(), 1);
        assert_eq!(rn.new_releases[0].version, "0.105.0");
        assert_eq!(rn.older_releases().len(), 1);
        assert_eq!(rn.new_releases[0].sections().len(), 1);
    }

    #[test]
    fn report_draft_and_health_warning_filters_behave_as_expected() {
        let mut draft = ReportDraft {
            kind: ReportKind::Bug,
            title: "Pane resize issue".to_string(),
            description: "Divider stops dragging.".to_string(),
            details: Some("acmd 0.105.0\nline 2 log\nline 3 log".to_string()),
            include_log: false,
            ..Default::default()
        };
        assert!(draft.can_send());
        assert_eq!(draft.shown_details(), "acmd 0.105.0");
        draft.include_log = true;
        assert!(draft.body().contains("line 2 log"));

        let health = vec![
            Health {
                id: HEALTH_SETUP_OFFER.to_string(),
                title: "Set up acmd".to_string(),
                ..Default::default()
            },
            Health {
                id: HEALTH_ACMD_OLDER.to_string(),
                title: "acmd is older".to_string(),
                detail: Some("daemon 0.104.0".to_string()),
                ..Default::default()
            },
        ];
        assert!(visible_health_warnings(&health, &[], &AcmdUpgradeState::Upgrading).is_empty());
        let shown = visible_health_warnings(
            &health,
            &[],
            &AcmdUpgradeState::Upgraded("0.105.0".to_string()),
        );
        assert_eq!(shown.len(), 1);
        assert!(shown[0].detail.as_deref().unwrap_or("").contains("0.105.0"));
    }
}
