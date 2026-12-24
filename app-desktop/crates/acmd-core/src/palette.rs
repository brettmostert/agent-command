//! The command palette: commands first, then places to go, then places to move
//! things to. What it offers depends on what's selected and shown.

use crate::fanout::can_fan_out_again;
use crate::moves::{MoveTo, Picked, can_move, destinations, ordered_workspaces, session_title};
use crate::sidebar::{entity_key, needs_you_ids};
use acmd_wire::{Group, Session, Snapshot, Workspace};

use crate::keymap::{KeyAction, Keymap};
use crate::mute::is_group_muted;
use crate::reply_popup::{PopupOpens, PopupStyle};
use crate::status::is_agent_session;

/// What the palette's entries depend on.
#[derive(Debug, Clone, Default)]
pub struct PaletteContext<'a> {
    pub snapshot: Option<&'a Snapshot>,
    pub focused_session_id: Option<&'a str>,
    /// What an action applies to: what's marked, else the sidebar's row, else
    /// the focused session.
    pub targets: Picked,
    pub shown_workspace: Option<&'a str>,
    pub focused_group: Option<&'a str>,
    pub muted_sessions: &'a [String],
    pub muted_groups: &'a [String],
    pub pane_count: usize,
    pub in_set: bool,
    pub is_side_by_side: bool,
    /// How many sessions Side by Side would show.
    pub side_by_side_count: usize,
    pub changes_popped_out: bool,
    pub speech_supported: bool,
    pub speech_enabled: bool,
    pub speech_speaking: bool,
    pub popup_enabled: bool,
    pub popup_popped_out: bool,
    pub popup_style: PopupStyle,
    pub popup_opens: PopupOpens,
    pub popup_auto_read: bool,
    pub agent_remote_control: bool,
    pub hosting_enabled: bool,
}

/// What a palette entry does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteCommand {
    // Sessions
    SelectSession(String),
    NextNeedsYou,
    NewSession {
        harness_kind: Option<String>,
        harness_id: Option<String>,
    },
    NewSessionOnHost(String),
    NewSessionInGroup(String),
    OpenNewSession,
    OpenResume,
    OpenTakeOver,
    OpenFanOut,
    /// One prompt to sessions that are there already.
    FanOutSessions(Vec<String>),
    /// More runs of a fan-out, by its group's key.
    FanOutAgain(String),
    ShowFanOutPrompt(String),
    // What's picked
    Rename(Picked),
    Archive(Picked),
    ToggleMute(Picked),
    /// Asks where to move it.
    OpenMove(Picked),
    Move {
        picked: Picked,
        to: MoveTo,
    },
    /// Moves it into a new group (or folder), once its form is filled in.
    MoveToNewGroup {
        picked: Picked,
        folder: bool,
    },
    SetRemote {
        ids: Vec<String>,
        on: bool,
    },
    OpenInEditor(String),
    OpenChanges,
    PopOutChanges(bool),
    OpenTranscript(String),
    InboxForSession(String),
    CopyText {
        label: String,
        text: String,
    },
    TakeOverInto(String),
    // Groups and workspaces
    NewGroup {
        folder: bool,
    },
    DeleteGroup(String),
    FocusGroup(Option<String>),
    ShowWorkspace(Option<String>),
    NewWorkspace,
    EditWorkspace(String),
    ArchiveWorkspace(String),
    OpenUrl(String),
    // Panes
    SplitRight,
    SplitDown,
    SplitRightAgent,
    SplitDownAgent,
    SplitRightPick,
    SplitDownPick,
    MoveOutOfSet(String),
    ClosePane,
    FocusLeft,
    FocusDown,
    FocusUp,
    FocusRight,
    EqualizePanes,
    ToggleSideBySide,
    // Screen
    ClearScreen,
    IncreaseFontSize,
    DecreaseFontSize,
    ResetFontSize,
    // Speech
    ToggleSpeechEnabled,
    ToggleReadAloud,
    TogglePopupAutoRead,
    // Reply popup and Inbox
    OpenInbox,
    TogglePopupEnabled,
    ToggleReplyPopup,
    PopOutPopup(bool),
    SetPopupStyle(PopupStyle),
    SetPopupOpens(PopupOpens),
    // Remote, settings and help
    ToggleAgentRemoteControl,
    ToggleHosting,
    OpenScheduled,
    OpenRemoteHosts,
    OpenRemoteSettings,
    OpenThemePicker,
    OpenSettings,
    OpenShortcuts,
    FocusSidebar,
    ToggleSidebar,
    OpenReleaseNotes,
    ReportBug,
    RequestFeature,
    Quit,
}

/// The palette's sections, in the order they're listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PaletteSection {
    Commands,
    GoTo,
    Move,
}

impl PaletteSection {
    pub const ALL: [Self; 3] = [Self::Commands, Self::GoTo, Self::Move];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Commands => "Commands",
            Self::GoTo => "Go to",
            Self::Move => "Move",
        }
    }

    /// The section after (or before) `shown`, going round through all of them.
    #[must_use]
    pub fn step(shown: Option<Self>, forward: bool) -> Option<Self> {
        let stops = [
            None,
            Some(Self::Commands),
            Some(Self::GoTo),
            Some(Self::Move),
        ];
        let at = stops.iter().position(|s| *s == shown).unwrap_or(0);
        let by = if forward { 1 } else { stops.len() - 1 };
        stops[(at + by) % stops.len()]
    }
}

/// One entry in the command palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteItem {
    pub id: String,
    pub section: PaletteSection,
    /// The heading it's listed under.
    pub group: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub shortcut: Option<String>,
    /// More words a search finds it by, such as `"diff"` for View changes.
    pub keywords: String,
    pub command: PaletteCommand,
}

struct Entries<'a> {
    keymap: &'a Keymap,
    items: Vec<PaletteItem>,
}

impl Entries<'_> {
    fn add(
        &mut self,
        section: PaletteSection,
        group: &str,
        title: impl Into<String>,
        keywords: &str,
        command: PaletteCommand,
    ) -> &mut PaletteItem {
        let at = self.items.len();
        self.items.push(PaletteItem {
            id: format!("palette-{at}"),
            section,
            group: group.to_string(),
            title: title.into(),
            subtitle: None,
            shortcut: None,
            keywords: keywords.to_string(),
            command,
        });
        &mut self.items[at]
    }

    fn command(
        &mut self,
        group: &str,
        title: impl Into<String>,
        action: Option<KeyAction>,
        keywords: &str,
        command: PaletteCommand,
    ) -> &mut PaletteItem {
        let shortcut = action.and_then(|a| self.keymap.shortcut_label(a));
        let item = self.add(PaletteSection::Commands, group, title, keywords, command);
        item.shortcut = shortcut;
        item
    }
}

/// The entries a search finds, best first in each section, or all of them when
/// `query` is empty. `only` keeps one section.
///
/// Commands come first, unless the search fits another section better: a
/// session's name beats a command that only has the word among its keywords.
#[must_use]
pub fn filter_palette(
    ctx: &PaletteContext<'_>,
    keymap: &Keymap,
    query: &str,
    only: Option<PaletteSection>,
) -> Vec<PaletteItem> {
    let mut items = entries(ctx, keymap);
    items.retain(|i| only.is_none_or(|s| s == i.section));
    let q = query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if q.is_empty() {
        return items;
    }
    let mut found: Vec<(u8, PaletteItem)> = items
        .into_iter()
        .filter_map(|mut item| {
            let rank = rank(&item, &q)?;
            item.group = item.section.label().to_string();
            Some((rank, item))
        })
        .collect();
    let best = PaletteSection::ALL.map(|s| {
        found
            .iter()
            .filter(|(_, i)| i.section == s)
            .map(|(r, _)| *r)
            .min()
    });
    found.sort_by_key(|(rank, i)| (best[i.section as usize], i.section, *rank));
    found.into_iter().map(|(_, item)| item).collect()
}

/// How well an entry fits a search: 0 is best, `None` is not at all.
fn rank(item: &PaletteItem, q: &str) -> Option<u8> {
    let title = item.title.to_lowercase();
    // "go to api" finds the session named api, as "move to api" finds the group.
    let said = match item.section {
        PaletteSection::GoTo => format!("go to {title}"),
        _ => title.clone(),
    };
    if title.starts_with(q) || said.starts_with(q) {
        return Some(0);
    }
    if title.contains(q) || said.contains(q) {
        return Some(1);
    }
    let rest = format!(
        "{said} {} {} {}",
        item.subtitle.as_deref().unwrap_or_default(),
        item.group,
        item.keywords
    )
    .to_lowercase();
    if q.split(' ').all(|word| said.contains(word)) {
        Some(2)
    } else if q.split(' ').all(|word| rest.contains(word)) {
        Some(3)
    } else if is_subsequence(q, &title) {
        Some(4)
    } else {
        None
    }
}

fn entries(ctx: &PaletteContext<'_>, keymap: &Keymap) -> Vec<PaletteItem> {
    let mut e = Entries {
        keymap,
        items: Vec::new(),
    };
    let live = |id: &str| {
        ctx.snapshot?
            .sessions
            .iter()
            .find(|s| s.id == id && s.archived_at.is_none())
    };
    let focused = ctx.focused_session_id.and_then(live);
    let target = match (ctx.targets.sessions.as_slice(), ctx.targets.is_empty()) {
        ([id], _) if ctx.targets.groups.is_empty() => live(id),
        (_, true) => focused,
        _ => None,
    };
    // The group the group commands are for: the one picked, else the session's.
    let group = ctx.snapshot.and_then(|snap| {
        let key = match (ctx.targets.groups.as_slice(), target) {
            ([key], _) => key.clone(),
            (_, Some(s)) => crate::moves::session_group_key(s)?,
            _ => return None,
        };
        crate::moves::group(snap, &key).filter(|g| g.archived_at.is_none())
    });

    if ctx.targets.len() > 1 {
        marked_commands(&mut e, ctx);
    } else if let Some(s) = target {
        session_commands(&mut e, ctx, s);
    }
    group_commands(&mut e, ctx, group);
    workspace_commands(&mut e, ctx, target);
    new_commands(&mut e, ctx);
    pane_commands(&mut e, ctx, focused);
    if focused.is_some() {
        screen_commands(&mut e);
    }
    app_commands(&mut e, ctx, focused);
    go_to(&mut e, ctx);
    move_to(&mut e, ctx, target, group);
    e.items
}

fn session_commands(e: &mut Entries<'_>, ctx: &PaletteContext<'_>, s: &Session) {
    use PaletteCommand as C;
    let harness = [s.harness_name.as_str(), s.harness_kind.as_str()]
        .into_iter()
        .find(|n| !n.is_empty())
        .unwrap_or("This");
    let section = format!("{harness} session");
    let section = section.as_str();
    let name = session_title(s);
    let picked = || Picked::session(&s.id);
    let local = s.host.as_deref().is_none_or(str::is_empty);

    e.command(
        section,
        "Rename…",
        Some(KeyAction::Rename),
        "session title",
        C::Rename(picked()),
    )
    .subtitle = Some(name.clone());
    e.command(
        section,
        "Archive…",
        Some(KeyAction::Archive),
        "stop hide",
        C::Archive(picked()),
    )
    .subtitle = Some(name.clone());
    if ctx.snapshot.is_some_and(|snap| can_move(snap, &picked())) {
        e.command(
            section,
            "Move…",
            None,
            "group folder workspace organize",
            C::OpenMove(picked()),
        )
        .subtitle = Some(name.clone());
    }
    e.command(
        section,
        "View changes",
        Some(KeyAction::ToggleChanges),
        "diff viewer git changes drawer",
        C::OpenChanges,
    );
    if is_agent_session(s) {
        e.command(
            section,
            "Open transcript",
            Some(KeyAction::OpenTranscript),
            "conversation log history",
            C::OpenTranscript(s.id.clone()),
        );
        e.command(
            section,
            "Take over from…",
            None,
            "handoff continue",
            C::TakeOverInto(s.id.clone()),
        );
    }
    if local && !s.cwd.is_empty() {
        e.command(
            section,
            "Open in editor",
            Some(KeyAction::OpenInEditor),
            "vscode cursor zed ide code",
            C::OpenInEditor(s.id.clone()),
        )
        .subtitle = Some(s.cwd.clone());
    }
    remote_command(e, section, &[s]);
    mute_command(e, ctx, section, "", &picked());
    e.command(
        section,
        format!("Inbox for {name}"),
        None,
        "questions replies messages",
        C::InboxForSession(s.id.clone()),
    );

    let agent_id = if s.harness_kind == "claude" {
        "Claude session ID".to_string()
    } else {
        format!("{harness} conversation ID")
    };
    for (label, text) in [
        ("folder path", Some(s.cwd.as_str())),
        ("session ID", Some(s.id.as_str())),
        (agent_id.as_str(), s.claude_session_id.as_deref()),
        ("transcript path", s.transcript_path.as_deref()),
    ] {
        if let Some(text) = text.filter(|t| !t.is_empty()) {
            e.command(
                section,
                format!("Copy {label}"),
                None,
                "clipboard",
                C::CopyText {
                    label: label.to_string(),
                    text: text.to_string(),
                },
            )
            .subtitle = Some(text.to_string());
        }
    }
}

/// Commands for several marked sessions and groups at once.
fn marked_commands(e: &mut Entries<'_>, ctx: &PaletteContext<'_>) {
    use PaletteCommand as C;
    let Some(snap) = ctx.snapshot else { return };
    let picked = &ctx.targets;
    let what = picked.describe(snap);
    let sessions: Vec<&Session> = snap
        .sessions
        .iter()
        .filter(|s| picked.sessions.contains(&s.id))
        .collect();
    if picked.groups.is_empty() {
        e.command(
            &what,
            "Rename…",
            Some(KeyAction::Rename),
            "sessions titles",
            C::Rename(picked.clone()),
        );
    }
    e.command(
        &what,
        "Archive…",
        Some(KeyAction::Archive),
        "stop hide",
        C::Archive(picked.clone()),
    );
    if can_move(snap, picked) {
        e.command(
            &what,
            "Move…",
            None,
            "group folder workspace organize",
            C::OpenMove(picked.clone()),
        );
    }
    if picked.sessions.len() > 1 {
        let ids = &picked.sessions;
        e.command(
            &what,
            format!("Fan out {} marked sessions…", ids.len()),
            Some(KeyAction::NewFanOut),
            "prompt send same compare parallel",
            C::FanOutSessions(ids.clone()),
        );
    }
    remote_command(e, &what, &sessions);
    mute_command(e, ctx, &what, "", picked);
}

/// Remote on or off for sessions on this machine: on, unless they all are.
fn remote_command(e: &mut Entries<'_>, section: &str, sessions: &[&Session]) {
    let local: Vec<_> = sessions
        .iter()
        .filter(|s| s.host.as_deref().is_none_or(str::is_empty))
        .collect();
    if local.is_empty() {
        return;
    }
    let on = local.iter().any(|s| !s.remote.unwrap_or(false));
    e.command(
        section,
        if on {
            "Turn Remote on"
        } else {
            "Turn Remote off"
        },
        None,
        "share remote session",
        PaletteCommand::SetRemote {
            ids: local.iter().map(|s| s.id.clone()).collect(),
            on,
        },
    );
}

/// Mute or Unmute. Left out for one thing that a group above it mutes: it can
/// only be unmuted there.
fn mute_command(
    e: &mut Entries<'_>,
    ctx: &PaletteContext<'_>,
    section: &str,
    name: &str,
    picked: &Picked,
) {
    let Some(snap) = ctx.snapshot else { return };
    let group_of = |key: &String| crate::moves::group(snap, key);
    let own = picked
        .sessions
        .iter()
        .all(|id| ctx.muted_sessions.contains(id))
        && picked
            .groups
            .iter()
            .filter_map(group_of)
            .all(|g| ctx.muted_groups.contains(&g.id));
    let above = match (picked.sessions.as_slice(), picked.groups.as_slice()) {
        ([id], []) => snap
            .sessions
            .iter()
            .find(|s| s.id == *id)
            .and_then(|s| s.group_id.clone()),
        ([], [key]) => group_of(key).and_then(|g| g.parent.clone()),
        _ => None,
    };
    if !own && above.is_some_and(|g| is_group_muted(&g, snap, ctx.muted_groups)) {
        return;
    }
    let verb = if own { "Unmute" } else { "Mute" };
    let title = format!("{verb} {name}");
    e.command(
        section,
        title.trim(),
        picked.groups.is_empty().then_some(KeyAction::ToggleMute),
        "notifications silence quiet",
        PaletteCommand::ToggleMute(picked.clone()),
    );
}

fn group_commands(e: &mut Entries<'_>, ctx: &PaletteContext<'_>, group: Option<&Group>) {
    use PaletteCommand as C;
    const SECTION: &str = "Groups";
    let Some(snap) = ctx.snapshot else { return };
    if let Some(key) = ctx.focused_group {
        let name = crate::moves::group(snap, key).map_or(key, |g| g.name.as_str());
        e.command(
            SECTION,
            format!("Leave focus on {name}"),
            Some(KeyAction::ListToggleFocus),
            "focus sidebar",
            C::FocusGroup(None),
        );
    }
    let Some(g) = group else { return };
    let key = entity_key(g.host.as_deref(), &g.id);
    let picked = Picked::group(&key);
    let name = &g.name;
    if !matches!(g.kind.as_str(), "schedule" | "fanout") {
        e.command(
            SECTION,
            format!("New session in {name}…"),
            None,
            "start group here",
            C::NewSessionInGroup(key.clone()),
        );
    }
    if can_fan_out_again(g) {
        e.command(
            SECTION,
            format!("Fan out {name} to another harness…"),
            None,
            "run prompt again add compare",
            C::FanOutAgain(key.clone()),
        );
    }
    if g.fanout.is_some() {
        e.command(
            SECTION,
            format!("Show {name}'s prompt…"),
            None,
            "fan-out read copy",
            C::ShowFanOutPrompt(key.clone()),
        );
    }
    if g.kind != "schedule" {
        e.command(
            SECTION,
            format!("Edit {name}…"),
            None,
            "rename color colour path folder group",
            C::Rename(picked.clone()),
        );
    }
    if can_move(snap, &picked) {
        e.command(
            SECTION,
            format!("Move {name}…"),
            None,
            "nest workspace top level group",
            C::OpenMove(picked.clone()),
        );
    }
    mute_command(e, ctx, SECTION, name, &picked);
    e.command(
        SECTION,
        format!("Archive group {name}…"),
        None,
        "stop hide",
        C::Archive(picked),
    );
    if g.kind != "schedule" {
        e.command(
            SECTION,
            format!("Delete group {name}…"),
            None,
            "remove",
            C::DeleteGroup(key),
        );
    }
}

fn workspace_commands(e: &mut Entries<'_>, ctx: &PaletteContext<'_>, target: Option<&Session>) {
    use PaletteCommand as C;
    const SECTION: &str = "Workspaces";
    let key = |w: &Workspace| entity_key(w.host.as_deref(), &w.id);
    e.command(
        SECTION,
        "New workspace…",
        None,
        "create add",
        C::NewWorkspace,
    );
    let Some(snap) = ctx.snapshot else { return };
    let all = ordered_workspaces(snap);
    // The one shown, else the one the session is in.
    let here = ctx.shown_workspace.map(str::to_string).or_else(|| {
        let s = target?;
        Some(entity_key(s.host.as_deref(), s.workspace_id.as_deref()?))
    });
    let Some(w) = here.and_then(|here| all.into_iter().find(|w| key(w) == here)) else {
        return;
    };
    for link in w.links.iter().flatten() {
        let name = link.name.as_deref().filter(|n| !n.is_empty());
        e.command(
            SECTION,
            format!("Open {}", name.unwrap_or(&link.url)),
            None,
            "workspace link url browser",
            C::OpenUrl(link.url.clone()),
        )
        .subtitle = name.is_some().then(|| link.url.clone());
    }
    e.command(
        SECTION,
        format!("Edit workspace {}…", w.name),
        None,
        "rename links description path",
        C::EditWorkspace(key(w)),
    );
    if !w.default.unwrap_or(false) {
        e.command(
            SECTION,
            format!("Archive workspace {}…", w.name),
            None,
            "stop hide",
            C::ArchiveWorkspace(key(w)),
        );
    }
}

fn new_commands(e: &mut Entries<'_>, ctx: &PaletteContext<'_>) {
    use PaletteCommand as C;
    const SECTION: &str = "New";
    e.command(
        SECTION,
        "New session…",
        Some(KeyAction::NewSessionPick),
        "start agent claude terminal choose",
        C::OpenNewSession,
    )
    .subtitle = Some("Choose harness and folder".to_string());
    for h in ctx
        .snapshot
        .iter()
        .flat_map(|s| s.harnesses.iter().flatten())
        .filter(|h| h.installed && h.kind != "terminal")
    {
        e.command(
            SECTION,
            format!("New {} session", h.name),
            None,
            "start agent",
            C::NewSession {
                harness_kind: Some(h.kind.clone()),
                harness_id: Some(h.id.clone()),
            },
        );
    }
    e.command(
        SECTION,
        "New terminal",
        Some(KeyAction::NewTerminal),
        "shell zsh bash session",
        C::NewSession {
            harness_kind: Some("terminal".to_string()),
            harness_id: None,
        },
    );
    for h in ctx
        .snapshot
        .iter()
        .flat_map(|s| s.remote_hosts.iter().flatten())
    {
        e.command(
            SECTION,
            format!("New session on {}…", h.name),
            None,
            "remote host start",
            C::NewSessionOnHost(h.name.clone()),
        )
        .subtitle = Some(h.address.clone());
    }
    e.command(
        SECTION,
        "New group…",
        None,
        "create add",
        C::NewGroup { folder: false },
    );
    e.command(
        SECTION,
        "New folder…",
        None,
        "create add group path",
        C::NewGroup { folder: true },
    );
    e.command(
        SECTION,
        "Fan-out…",
        Some(KeyAction::NewFanOut),
        "new parallel compare multi",
        C::OpenFanOut,
    )
    .subtitle = Some("Run one prompt in multiple harnesses".to_string());
    e.command(
        SECTION,
        "Resume a session…",
        Some(KeyAction::ResumeSession),
        "history old conversation continue",
        C::OpenResume,
    );
    e.command(
        SECTION,
        "Take over from a session…",
        Some(KeyAction::TakeOver),
        "handoff continue",
        C::OpenTakeOver,
    );
}

fn pane_commands(e: &mut Entries<'_>, ctx: &PaletteContext<'_>, focused: Option<&Session>) {
    use KeyAction as K;
    use PaletteCommand as C;
    const SECTION: &str = "Panes";
    for (title, key, words, command) in [
        (
            "Split right",
            K::SplitRight,
            "horizontal terminal",
            C::SplitRight,
        ),
        (
            "Split down",
            K::SplitDown,
            "vertical terminal",
            C::SplitDown,
        ),
        (
            "Split right with agent",
            K::SplitRightAgent,
            "horizontal claude",
            C::SplitRightAgent,
        ),
        (
            "Split down with agent",
            K::SplitDownAgent,
            "vertical claude",
            C::SplitDownAgent,
        ),
        (
            "Split right…",
            K::SplitRightPick,
            "horizontal choose harness",
            C::SplitRightPick,
        ),
        (
            "Split down…",
            K::SplitDownPick,
            "vertical choose harness",
            C::SplitDownPick,
        ),
        ("Close pane", K::ClosePane, "", C::ClosePane),
    ] {
        e.command(SECTION, title, Some(key), words, command);
    }
    if let Some(s) = focused.filter(|_| ctx.in_set) {
        e.command(
            SECTION,
            "Move out of set",
            None,
            "unsplit detach set remove",
            C::MoveOutOfSet(s.id.clone()),
        );
    }
    if ctx.pane_count > 1 {
        for (title, key, command) in [
            ("Focus left pane", K::FocusLeft, C::FocusLeft),
            ("Focus down pane", K::FocusDown, C::FocusDown),
            ("Focus up pane", K::FocusUp, C::FocusUp),
            ("Focus right pane", K::FocusRight, C::FocusRight),
            ("Equalize panes", K::EqualizePanes, C::EqualizePanes),
        ] {
            e.command(SECTION, title, Some(key), "navigate balance", command);
        }
    }
    let side = if ctx.is_side_by_side {
        "Leave side by side".to_string()
    } else if ctx.side_by_side_count > 1 {
        format!("Side by side ({} sessions)", ctx.side_by_side_count)
    } else {
        return;
    };
    e.command(
        SECTION,
        side,
        Some(K::SideBySide),
        "columns compare",
        C::ToggleSideBySide,
    );
}

fn screen_commands(e: &mut Entries<'_>) {
    use PaletteCommand as C;
    for (title, words, command) in [
        ("Clear screen", "terminal reset", C::ClearScreen),
        (
            "Increase font size",
            "zoom larger text",
            C::IncreaseFontSize,
        ),
        (
            "Decrease font size",
            "zoom smaller text",
            C::DecreaseFontSize,
        ),
        ("Reset font size", "zoom default text", C::ResetFontSize),
    ] {
        e.command("Screen", title, None, words, command);
    }
}

#[allow(clippy::too_many_lines)]
fn app_commands(e: &mut Entries<'_>, ctx: &PaletteContext<'_>, focused: Option<&Session>) {
    use KeyAction as K;
    use PaletteCommand as C;
    const APP: &str = "App";
    let pick = |on: bool, yes: &'static str, no: &'static str| if on { yes } else { no };

    e.command(
        APP,
        "Inbox",
        Some(K::OpenInbox),
        "questions messages attention",
        C::OpenInbox,
    );
    e.command(
        APP,
        "Scheduled jobs",
        Some(K::OpenScheduled),
        "cron timer automation",
        C::OpenScheduled,
    );
    if ctx.speech_supported {
        e.command(
            APP,
            pick(ctx.speech_enabled, "Turn speech off", "Turn speech on"),
            None,
            "read aloud voice tts enable disable",
            C::ToggleSpeechEnabled,
        );
        if (ctx.speech_enabled && focused.is_some_and(is_agent_session)) || ctx.speech_speaking {
            e.command(
                APP,
                pick(
                    ctx.speech_speaking,
                    "Stop reading",
                    "Read the latest message aloud",
                ),
                Some(K::ReadAloud),
                "read aloud speech speak voice tts last message",
                C::ToggleReadAloud,
            );
        }
        e.command(
            APP,
            pick(
                ctx.popup_auto_read,
                "Stop reading aloud in the popup",
                "Read aloud in the popup",
            ),
            None,
            "speech tts auto",
            C::TogglePopupAutoRead,
        );
    }
    e.command(
        APP,
        pick(ctx.popup_enabled, "Turn popup off", "Turn popup on"),
        Some(K::ToggleReplyPopup),
        "reply auto enable disable",
        C::TogglePopupEnabled,
    );
    e.command(
        APP,
        "Open reply popup",
        Some(K::GlobalReplyPopup),
        "quick overlay",
        C::ToggleReplyPopup,
    );
    e.command(
        APP,
        pick(
            ctx.popup_popped_out,
            "Show the popup in the app's window",
            "Always show the popup in its own window",
        ),
        None,
        "reply pop out put back",
        C::PopOutPopup(!ctx.popup_popped_out),
    );
    for style in [PopupStyle::Window, PopupStyle::Overlay] {
        if style != ctx.popup_style {
            e.command(
                APP,
                format!("Popup style: {}", style.label()),
                None,
                "reply",
                C::SetPopupStyle(style),
            );
        }
    }
    for opens in [
        PopupOpens::NeedsYou,
        PopupOpens::Everything,
        PopupOpens::Never,
    ] {
        if opens != ctx.popup_opens {
            e.command(
                APP,
                format!("Popup opens for: {}", opens.label()),
                None,
                "reply policy",
                C::SetPopupOpens(opens),
            );
        }
    }
    e.command(
        APP,
        pick(
            ctx.changes_popped_out,
            "Put changes back in the main window",
            "Show changes in their own window",
        ),
        None,
        "diff pop out",
        C::PopOutChanges(!ctx.changes_popped_out),
    );
    e.command(
        APP,
        pick(
            ctx.agent_remote_control,
            "Turn Agent Remote Control off for new sessions",
            "Turn Agent Remote Control on for new sessions",
        ),
        None,
        "claude antigravity",
        C::ToggleAgentRemoteControl,
    );
    e.command(
        APP,
        pick(ctx.hosting_enabled, "Turn Hosting off", "Turn Hosting on"),
        None,
        "mtls host server remote",
        C::ToggleHosting,
    );
    for (title, key, words, command) in [
        (
            "Remote hosts…",
            Some(K::OpenRemoteHosts),
            "browse machines tailscale",
            C::OpenRemoteHosts,
        ),
        (
            "Remote settings…",
            None,
            "tailscale certificates pairing",
            C::OpenRemoteSettings,
        ),
        (
            "Change theme…",
            Some(K::ThemePicker),
            "colors ghostty dark light appearance",
            C::OpenThemePicker,
        ),
        (
            "Settings…",
            Some(K::OpenSettings),
            "preferences config",
            C::OpenSettings,
        ),
        (
            "Keyboard shortcuts…",
            Some(K::OpenShortcuts),
            "keybindings hotkeys",
            C::OpenShortcuts,
        ),
        (
            "Focus sidebar",
            Some(K::FocusSidebar),
            "sessions list keyboard",
            C::FocusSidebar,
        ),
        (
            "Collapse or expand sidebar",
            Some(K::ToggleSidebar),
            "panel strip view",
            C::ToggleSidebar,
        ),
        (
            "Release notes",
            None,
            "changelog updates help",
            C::OpenReleaseNotes,
        ),
        ("Report a bug…", None, "issue feedback help", C::ReportBug),
        (
            "Request a feature…",
            None,
            "suggestion feedback help",
            C::RequestFeature,
        ),
        ("Quit", Some(K::Quit), "exit close", C::Quit),
    ] {
        e.command(APP, title, key, words, command);
    }
}

/// Sessions, those that need you first, then groups and workspaces to show.
fn go_to(e: &mut Entries<'_>, ctx: &PaletteContext<'_>) {
    use PaletteCommand as C;
    let to = PaletteSection::GoTo;
    let section = to.label();
    let Some(snap) = ctx.snapshot else { return };
    let waiting = needs_you_ids(snap);
    if !waiting.is_empty() {
        let shortcut = e.keymap.shortcut_label(KeyAction::NextNeedsYou);
        e.add(
            to,
            section,
            "Next session that needs you",
            "waiting error attention",
            C::NextNeedsYou,
        )
        .shortcut = shortcut;
    }
    let mut sessions: Vec<&Session> = snap
        .sessions
        .iter()
        .filter(|s| s.archived_at.is_none() && ctx.focused_session_id != Some(s.id.as_str()))
        .collect();
    sessions.sort_by_key(|s| !waiting.contains(&s.id));
    for s in sessions {
        let group = crate::moves::session_group_key(s)
            .and_then(|key| crate::moves::group(snap, &key))
            .map(|g| g.name.as_str());
        let place = [group, s.host.as_deref(), Some(s.status.as_str())]
            .into_iter()
            .flatten()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        e.add(
            to,
            section,
            session_title(s),
            &format!("session {} {} {}", s.cwd, s.harness_name, s.id),
            C::SelectSession(s.id.clone()),
        )
        .subtitle = Some(place);
    }
    let spaces = ordered_workspaces(snap);
    if ctx.shown_workspace.is_some() {
        e.add(
            to,
            section,
            "All workspaces",
            "show filter",
            C::ShowWorkspace(None),
        );
    }
    for w in &spaces {
        let key = entity_key(w.host.as_deref(), &w.id);
        if spaces.len() > 1 && ctx.shown_workspace != Some(key.as_str()) {
            e.add(
                to,
                section,
                format!("Workspace {}", w.name),
                "show filter",
                C::ShowWorkspace(Some(key)),
            )
            .subtitle = w.host.clone().filter(|h| !h.is_empty());
        }
    }
    for g in snap.groups.iter().filter(|g| g.archived_at.is_none()) {
        let key = entity_key(g.host.as_deref(), &g.id);
        if ctx.focused_group != Some(key.as_str()) {
            e.add(
                to,
                section,
                format!("Focus on {}", g.name),
                "group folder show only sidebar",
                C::FocusGroup(Some(key)),
            )
            .subtitle = g.host.clone().filter(|h| !h.is_empty());
        }
    }
}

/// Everywhere the picked things can move to, and a new group for sessions.
fn move_to(
    e: &mut Entries<'_>,
    ctx: &PaletteContext<'_>,
    target: Option<&Session>,
    group: Option<&Group>,
) {
    use PaletteCommand as C;
    let to = PaletteSection::Move;
    let Some(snap) = ctx.snapshot else { return };
    let picked = match target {
        Some(s) => Picked::session(&s.id),
        None => ctx.targets.clone(),
    };
    let mut add_all = |picked: Picked, what: &str| {
        if !can_move(snap, &picked) {
            return;
        }
        let section = format!("Move {}", picked.describe(snap));
        for place in destinations(snap, &picked) {
            e.add(
                to,
                &section,
                format!("Move {what}to {}", place.title),
                &format!("{} organize", place.kind),
                C::Move {
                    picked: picked.clone(),
                    to: place.to,
                },
            )
            .subtitle = Some(place.place).filter(|p| !p.is_empty());
        }
        if picked.groups.is_empty() {
            for (title, folder) in [
                ("Move to a new group…", false),
                ("Move to a new folder…", true),
            ] {
                e.add(
                    to,
                    &section,
                    title,
                    "create organize",
                    C::MoveToNewGroup {
                        picked: picked.clone(),
                        folder,
                    },
                );
            }
        }
    };
    let only_group = ctx.targets.sessions.is_empty() && ctx.targets.groups.len() == 1;
    if !picked.is_empty() && !only_group {
        add_all(picked, "");
    }
    if let Some(g) = group {
        let picked = Picked::group(&entity_key(g.host.as_deref(), &g.id));
        add_all(picked, &format!("{} ", g.name));
    }
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut chars = needle.chars();
    let Some(mut cur) = chars.next() else {
        return true;
    };
    for h in haystack.chars() {
        if h == cur {
            if let Some(next) = chars.next() {
                cur = next;
            } else {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use acmd_wire::Session;

    #[test]
    fn filters_context_session_commands_including_read_aloud_and_diff() {
        let snap = Snapshot {
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    name: "Build Rune UI".to_string(),
                    cwd: "/repo/agent-command".to_string(),
                    status: "busy".to_string(),
                    harness_kind: "claude".to_string(),
                    harness_name: "Claude".to_string(),
                    ..Default::default()
                },
                Session {
                    id: "s2".to_string(),
                    name: "Fix remote TLS".to_string(),
                    cwd: "/repo/agent-command".to_string(),
                    status: "waiting".to_string(),
                    harness_kind: "claude".to_string(),
                    harness_name: "Claude".to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let keymap = Keymap::defaults(true);
        let ctx = PaletteContext {
            snapshot: Some(&snap),
            focused_session_id: Some("s1"),
            pane_count: 2,
            speech_supported: true,
            speech_enabled: true,
            popup_enabled: true,
            ..PaletteContext::default()
        };

        let read_matches = filter_palette(&ctx, &keymap, "read aloud", None);
        assert!(
            read_matches
                .iter()
                .any(|i| i.command == PaletteCommand::ToggleReadAloud)
        );

        let diff_matches = filter_palette(&ctx, &keymap, "diff", None);
        assert!(
            diff_matches
                .iter()
                .any(|i| i.command == PaletteCommand::OpenChanges)
        );

        let copy_matches = filter_palette(&ctx, &keymap, "copy folder", None);
        assert!(
            copy_matches
                .iter()
                .any(|i| matches!(i.command, PaletteCommand::CopyText { .. }))
        );

        let session_matches = filter_palette(&ctx, &keymap, "remote tls", None);
        assert_eq!(
            session_matches[0].command,
            PaletteCommand::SelectSession("s2".to_string())
        );
    }

    #[test]
    fn palette_covers_groups_workspaces_sets_and_non_macos_shortcuts() {
        let snap = Snapshot {
            workspaces: Some(vec![acmd_wire::Workspace {
                id: "ws1".to_string(),
                name: "Main WS".to_string(),
                ..Default::default()
            }]),
            groups: vec![Group {
                id: "g1".to_string(),
                name: "Backend".to_string(),
                kind: "group".to_string(),
                ..Default::default()
            }],
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    name: "API".to_string(),
                    group_id: Some("g1".to_string()),
                    workspace_id: Some("ws1".to_string()),
                    status: "paused".to_string(),
                    harness_kind: "claude".to_string(),
                    capabilities: Some(vec!["diff".to_string(), "transcript".to_string()]),
                    ..Default::default()
                },
                Session {
                    id: "s2".to_string(),
                    name: "Worker".to_string(),
                    group_id: Some("g1".to_string()),
                    status: "waiting".to_string(),
                    harness_kind: "claude".to_string(),
                    ..Default::default()
                },
            ],
            remote_hosts: Some(vec![acmd_wire::RemoteHost {
                name: "linux-box".to_string(),
                state: "connected".to_string(),
                ..Default::default()
            }]),
            ..Default::default()
        };
        let keymap = Keymap::defaults(false);
        let ctx = PaletteContext {
            snapshot: Some(&snap),
            focused_session_id: Some("s1"),
            focused_group: None,
            pane_count: 2,
            in_set: true,
            is_side_by_side: true,
            speech_supported: true,
            speech_enabled: false,
            popup_enabled: false,
            hosting_enabled: true,
            ..PaletteContext::default()
        };

        let all = filter_palette(&ctx, &keymap, "", None);
        assert!(
            all.iter()
                .any(|i| matches!(i.command, PaletteCommand::MoveOutOfSet(_)))
        );
        assert!(
            all.iter()
                .any(|i| matches!(i.command, PaletteCommand::ToggleSideBySide))
        );
        assert!(
            all.iter()
                .any(|i| matches!(i.command, PaletteCommand::DeleteGroup(_)))
        );
        assert!(all.iter().any(|i| i.title == "Turn speech on"));
        assert!(all.iter().any(|i| i.title == "Turn popup on"));

        // Subsequence match test.
        let subseq = filter_palette(&ctx, &keymap, "shc", None);
        assert!(!subseq.is_empty());
    }

    fn places() -> Snapshot {
        let group = |id: &str, name: &str| Group {
            id: id.to_string(),
            name: name.to_string(),
            kind: "group".to_string(),
            workspace_id: Some("w1".to_string()),
            ..Default::default()
        };
        let session = |id: &str, name: &str, group: Option<&str>| Session {
            id: id.to_string(),
            name: name.to_string(),
            group_id: group.map(str::to_string),
            workspace_id: Some("w1".to_string()),
            harness_kind: "claude".to_string(),
            status: "done".to_string(),
            ..Default::default()
        };
        Snapshot {
            workspaces: Some(vec![Workspace {
                id: "w1".to_string(),
                name: "Main".to_string(),
                links: Some(vec![acmd_wire::Link {
                    name: Some("Board".to_string()),
                    url: "https://example.com/board".to_string(),
                }]),
                ..Default::default()
            }]),
            groups: vec![group("g1", "Backend"), group("g2", "Archive tools")],
            sessions: vec![
                session("s1", "api", Some("g1")),
                session("s2", "web", None),
                session("s3", "backend notes", None),
            ],
            ..Default::default()
        }
    }

    fn titles(ctx: &PaletteContext<'_>, q: &str, only: Option<PaletteSection>) -> Vec<String> {
        filter_palette(ctx, &Keymap::defaults(true), q, only)
            .into_iter()
            .map(|i| i.title)
            .collect()
    }

    #[test]
    fn commands_come_first_then_places_to_go_then_places_to_move_to() {
        let snap = places();
        let ctx = PaletteContext {
            snapshot: Some(&snap),
            focused_session_id: Some("s1"),
            ..Default::default()
        };
        for query in ["", "ba"] {
            let sections: Vec<_> = filter_palette(&ctx, &Keymap::defaults(true), query, None)
                .iter()
                .map(|i| i.section)
                .collect();
            assert!(sections.contains(&PaletteSection::Move), "{query}");
            let first_of = |s| sections.iter().position(|x| *x == s);
            assert!(
                first_of(PaletteSection::GoTo) < first_of(PaletteSection::Move),
                "{query}: {sections:?}"
            );
            let mut runs = sections.clone();
            runs.dedup();
            assert_eq!(runs.len(), 3, "{query}: each section is listed once");
        }
        let archive = titles(&ctx, "archive", None);
        assert_eq!(archive[0], "Archive…", "a command wins a tie");
    }

    #[test]
    fn a_search_can_say_go_to_or_move_to() {
        let snap = places();
        let ctx = PaletteContext {
            snapshot: Some(&snap),
            focused_session_id: Some("s1"),
            ..Default::default()
        };
        assert_eq!(titles(&ctx, "go to web", None)[0], "web");
        assert_eq!(titles(&ctx, "web", None)[0], "web");
        assert_eq!(titles(&ctx, "move tools", None)[0], "Move to Archive tools");
        let moves = titles(&ctx, "", Some(PaletteSection::Move));
        assert_eq!(
            moves[..4],
            [
                "Move to No group in Main",
                "Move to Archive tools",
                "Move to a new group…",
                "Move to a new folder…"
            ],
            "nowhere it already is"
        );
        assert_eq!(
            titles(&ctx, "backend", Some(PaletteSection::GoTo)),
            ["backend notes", "Focus on Backend"]
        );
    }

    #[test]
    fn a_session_can_go_in_the_first_group_made() {
        let mut snap = places();
        snap.groups.clear();
        let ctx = PaletteContext {
            snapshot: Some(&snap),
            focused_session_id: Some("s2"),
            ..Default::default()
        };
        assert!(titles(&ctx, "", None).contains(&"Move…".to_string()));
        assert_eq!(
            titles(&ctx, "", Some(PaletteSection::Move)),
            ["Move to a new group…", "Move to a new folder…"]
        );
    }

    #[test]
    fn it_acts_on_what_is_marked_or_on_the_sidebars_row() {
        let snap = places();
        let mut ctx = PaletteContext {
            snapshot: Some(&snap),
            focused_session_id: Some("s1"),
            targets: Picked::from_cursor_ids(["s2", "s3"]),
            ..Default::default()
        };
        let keymap = Keymap::defaults(true);
        let items = filter_palette(&ctx, &keymap, "", None);
        assert_eq!(items[0].group, "2 sessions");
        let to_backend = items
            .iter()
            .find(|i| i.title == "Move to Backend")
            .expect("both can go there");
        assert_eq!(
            to_backend.command,
            PaletteCommand::Move {
                picked: ctx.targets.clone(),
                to: MoveTo::Group("g1".to_string())
            }
        );

        ctx.targets = Picked::group("g2");
        let all = titles(&ctx, "", None);
        assert!(all.contains(&"Edit Archive tools…".to_string()));
        assert!(all.contains(&"Move Archive tools to Backend".to_string()));
        assert!(!all.contains(&"Edit Backend…".to_string()));
    }

    #[test]
    fn fan_outs_and_harnesses_go_by_their_own_names() {
        let mut snap = places();
        snap.harnesses = Some(vec![acmd_wire::Harness {
            id: "h1".to_string(),
            name: "Work".to_string(),
            // The product's name, not the harness's.
            title: "Claude".to_string(),
            kind: "claude".to_string(),
            installed: true,
            ..Default::default()
        }]);
        snap.groups.push(Group {
            id: "fan".to_string(),
            name: "Compare".to_string(),
            kind: "fanout".to_string(),
            fanout: Some(acmd_wire::FanOut::default()),
            ..Group::default()
        });
        let mut ctx = PaletteContext {
            snapshot: Some(&snap),
            targets: Picked::from_cursor_ids(["s2", "s3"]),
            ..Default::default()
        };
        let all = titles(&ctx, "", None);
        assert!(all.contains(&"New Work session".to_string()));
        assert!(all.contains(&"Fan out 2 marked sessions…".to_string()));
        ctx.targets = Picked::group("fan");
        let all = titles(&ctx, "", None);
        assert!(all.contains(&"Fan out Compare to another harness…".to_string()));
        assert!(all.contains(&"Show Compare's prompt…".to_string()));
    }

    #[test]
    fn the_shown_workspace_has_its_links() {
        let snap = places();
        let ctx = PaletteContext {
            snapshot: Some(&snap),
            shown_workspace: Some("w1"),
            ..Default::default()
        };
        let found = filter_palette(&ctx, &Keymap::defaults(true), "board", None);
        assert_eq!(
            found[0].command,
            PaletteCommand::OpenUrl("https://example.com/board".to_string())
        );
        assert!(titles(&ctx, "", None).contains(&"Edit workspace Main…".to_string()));
    }

    #[test]
    fn something_its_group_mutes_has_no_unmute_of_its_own() {
        let snap = places();
        let groups = vec!["g1".to_string()];
        let ctx = PaletteContext {
            snapshot: Some(&snap),
            focused_session_id: Some("s1"),
            targets: Picked::session("s1"),
            muted_groups: &groups,
            ..Default::default()
        };
        let all = titles(&ctx, "", None);
        assert!(!all.contains(&"Mute".to_string()) && !all.contains(&"Unmute".to_string()));
        assert!(all.contains(&"Unmute Backend".to_string()));
    }
}
