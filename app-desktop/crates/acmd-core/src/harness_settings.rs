//! A harness's settings: what they start as, and how they're said.

use std::collections::BTreeMap;

use acmd_wire::{Harness, Setting};

/// Each setting's values, by its key. Most settings have one.
pub type SettingValues = BTreeMap<String, Vec<String>>;

/// The values a text field holds: one a line.
#[must_use]
pub fn setting_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// What a kind of harness is called.
#[must_use]
pub fn harness_kind_title(kind: &str) -> &str {
    match kind {
        "claude" | "" => "Claude",
        "antigravity" => "Antigravity",
        other => other,
    }
}

/// What a setting left empty means: the harness's value, or its default.
#[must_use]
pub fn inherited(setting: &Setting, from: &Harness) -> String {
    let values = from.settings.as_ref().and_then(|s| s.get(&setting.key));
    match values.filter(|v| !v.is_empty()) {
        Some(values) => format!("{}'s: {}", from.name, values.join(", ")),
        None => format!("{}'s default", harness_kind_title(&from.kind)),
    }
}

/// Settings in a line, in the order the harness lists them: "opus · auto".
#[must_use]
pub fn settings_summary(values: &SettingValues, order: &[Setting]) -> String {
    let known = order.iter().filter_map(|s| {
        let v = values.get(&s.key)?;
        Some(match (s.kind.as_str(), v.first().map(String::as_str)) {
            ("switch", Some("on")) => s.label.clone(),
            ("switch", _) => format!("no {}", s.label.to_lowercase()),
            _ => v.join(", "),
        })
    });
    let others = values
        .iter()
        .filter(|(key, _)| !order.iter().any(|s| &s.key == *key))
        .map(|(_, v)| v.join(", "));
    known.chain(others).collect::<Vec<_>>().join(" · ")
}

/// Why a harness can't have this name, as the daemon would say it.
#[must_use]
pub fn harness_name_problem<'a>(
    name: &str,
    mut others: impl Iterator<Item = &'a Harness>,
) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Some("Give it a name");
    }
    let word = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_ascii_alphabetic());
    if !name.split(' ').all(word) {
        return Some("Use letters, with single spaces between words");
    }
    others
        .any(|h| slug(&h.name) == slug(name))
        .then_some("Another harness has that name")
}

fn slug(name: &str) -> String {
    name.trim().to_lowercase().replace(' ', "_")
}

/// The folder a new Claude harness gets, for its own sign-in.
#[must_use]
pub fn default_harness_folder(name: &str) -> String {
    format!("~/.claude-{}", slug(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(key: &str, kind: &str) -> Setting {
        Setting {
            key: key.to_string(),
            label: key.to_uppercase(),
            kind: kind.to_string(),
            ..Setting::default()
        }
    }

    fn one(key: &str, value: &str) -> (String, Vec<String>) {
        (key.to_string(), setting_lines(value))
    }

    #[test]
    fn a_summary_follows_the_harnesss_order() {
        let order = [
            setting("model", "text"),
            setting("sandbox", "switch"),
            setting("ask", "switch"),
        ];
        let values = SettingValues::from([
            one("ask", "off"),
            one("extra", "x\n\n y "),
            one("model", "opus"),
            one("sandbox", "on"),
        ]);
        assert_eq!(
            settings_summary(&values, &order),
            "opus · SANDBOX · no ask · x, y"
        );
        assert_eq!(settings_summary(&SettingValues::new(), &order), "");
    }

    #[test]
    fn an_empty_setting_says_what_it_falls_back_to() {
        let mut work = Harness {
            name: "Work".to_string(),
            kind: "claude".to_string(),
            ..Harness::default()
        };
        let model = setting("model", "text");
        assert_eq!(inherited(&model, &work), "Claude's default");
        work.settings = Some(SettingValues::from([one("model", "opus")]));
        assert_eq!(inherited(&model, &work), "Work's: opus");
    }

    #[test]
    fn names_are_checked_as_the_daemon_does() {
        let taken = [Harness {
            name: "My Work".to_string(),
            ..Harness::default()
        }];
        let problem = |name: &str| harness_name_problem(name, taken.iter());
        assert_eq!(problem("Home"), None);
        assert_eq!(problem(" "), Some("Give it a name"));
        assert!(problem("Work 2").is_some());
        assert!(problem("a  b").is_some());
        assert_eq!(problem("my work"), Some("Another harness has that name"));
        assert_eq!(default_harness_folder("My Work "), "~/.claude-my_work");
    }
}
