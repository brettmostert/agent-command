// Package core holds acmd's session model and the status state machine.
// It does no I/O: callers feed it events from hooks, the
// `claude agents --json` reconciler and transcript tailing, and persist the
// result.
package core

import (
	"slices"
	"time"
)

// Status is a session's user-visible state.
type Status string

// Statuses.
const (
	StatusStarting Status = "starting"
	StatusBusy     Status = "busy"
	StatusWaiting  Status = "waiting"
	StatusDone     Status = "done"
	StatusError    Status = "error"
	StatusPaused   Status = "paused"
	// StatusRunning: a terminal whose shell runs; it has no finer status.
	StatusRunning Status = "running"
	// StatusUnknown: an agent runs in a terminal but sends no status events
	// (its hooks aren't installed, or acmd doesn't know it). StatusDetail names it.
	StatusUnknown Status = "unknown"
	// StatusFinished: the user finished the session (claude stop); its
	// conversation is kept and showing it resumes it.
	StatusFinished Status = "finished"
	StatusArchived Status = "archived"
)

// NeedsAttention reports whether reaching this status should mark a session
// unseen and may notify.
func (s Status) NeedsAttention() bool {
	return s == StatusWaiting || s == StatusDone || s == StatusError
}

// Kind says where a session runs.
type Kind string

// KindHosted is the one kind: an interactive CLI that acmd hosts under its
// own PTY. It's on the wire, where clients check it.
const KindHosted Kind = "hosted"

// What a session runs.
const (
	HarnessClaude   = "claude"
	HarnessTerminal = "terminal"
	// HarnessAntigravity is Google's Antigravity CLI (agy). Its conversation id
	// is kept in ClaudeSessionID too.
	HarnessAntigravity = "antigravity"
)

// AgentName is how messages name the agent a harness runs: "Claude" (also
// for a terminal, whose agent is usually Claude) or "Antigravity".
func AgentName(harness string) string {
	if harness == HarnessAntigravity {
		return antigravityAgent
	}
	return "Claude"
}

// AgentApp is how messages name the program a harness runs, as in "the
// installed Claude Code".
func AgentApp(harness string) string {
	if harness == HarnessAntigravity {
		return "Antigravity CLI"
	}
	return "Claude Code"
}

// NameSource says whether a session's name may still be replaced automatically.
type NameSource string

// Name sources.
const (
	NameAuto NameSource = "auto"
	NameUser NameSource = "user"
)

// Session is an acmd session. Its ID is stable while Claude's
// session id changes on /clear, forks and moves into the background.
type Session struct {
	ID          string
	Name        string
	Description string
	GroupID     string
	// WorkspaceID is the workspace it's in: its group's, when it's in one.
	WorkspaceID     string
	NameSource      NameSource
	Cwd             string
	ClaudeSessionID string
	ClaudeHistory   []string
	TranscriptPath  string
	// Subagents are the sub-agents of its current conversation (Claude's
	// Agent tool), oldest first. The daemon reads them from beside the
	// transcript.
	Subagents    []Subagent
	Status       Status
	StatusDetail string
	Unseen       bool
	Kind         Kind
	HarnessKind  string // HarnessClaude, HarnessTerminal or HarnessAntigravity
	// HarnessID is the harness it runs in ("" for a terminal, and for a
	// session its hooks found before it's matched to one).
	HarnessID string
	// HarnessName is that harness's name. The daemon fills it in as it
	// sends a session; it isn't stored, as a harness can be renamed.
	HarnessName string
	Pid         int
	// Remote: clients of this acmd's Hosting may see and use it (Remote sessions).
	Remote bool
	// Host is the Remote host a session added from one runs on ("" for a
	// session on this machine), and RemoteID its id there. HostGone: the host
	// no longer offers it (ended there, or no longer Remote), so it can only
	// be removed.
	Host     string
	RemoteID string
	HostGone bool
	// Worktree is the git worktree acmd made for it ("" for none): its own
	// folder, removed when the session is deleted, if nothing in it changed.
	Worktree string
	// ParentSession is the session that started it ("" for none), on the
	// same machine: acmd new run inside that session. Its parent's group is
	// where it starts, unless it's given one.
	ParentSession string
	// JobID is the scheduled job that started it ("" if none did). A job that
	// continues an existing session leaves it as it was.
	JobID       string
	CreatedAt   time.Time
	LastEventAt time.Time
	ArchivedAt  time.Time
	// StatusSince is when Status last changed. The store keeps it.
	StatusSince time.Time
	// SetID is the set it's in ("" for none), and SetOrder its place there
	// (from 1). Only the store's set functions change them.
	SetID    string
	SetOrder int
}

// Attention is why a session needs you, and how urgently: Rank 1 is the
// most urgent. Reasons can be added; clients show one they don't know
// generically, and still order it by Rank.
type Attention struct {
	Rank   int       `json:"rank"`
	Reason string    `json:"reason"`
	Since  time.Time `json:"since,omitzero"` // when it started needing you
}

// Attention reasons.
const (
	NeedsWaiting    = "waiting"     // it asks you something
	NeedsError      = "error"       // it stopped on an error
	NeedsUnseenDone = "unseen_done" // it finished a turn you haven't looked at
)

// Attention says whether s needs you; nil when it doesn't.
func (s *Session) Attention() *Attention {
	since := s.StatusSince
	if since.IsZero() {
		since = s.LastEventAt
	}
	switch {
	case s.Status == StatusWaiting:
		return &Attention{Rank: 1, Reason: NeedsWaiting, Since: since}
	case s.Status == StatusError:
		return &Attention{Rank: 2, Reason: NeedsError, Since: since}
	case s.Status == StatusDone && s.Unseen:
		return &Attention{Rank: 3, Reason: NeedsUnseenDone, Since: since}
	}
	return nil
}

// Set is sessions made together by splitting panes. Its group and host are
// its sessions': they are all in one group, on one host.
type Set struct {
	ID        string
	GroupID   string
	Host      string // "" for this machine
	CreatedAt time.Time
}

// Group is a session group, or (with a Path) a folder.
type Group struct {
	ID string
	// Host is the Remote host the group is on, for a host's tree; "" for this
	// machine's. Ids are unique only within their host.
	Host  string
	Name  string
	Color string
	// WorkspaceID is the workspace it's in. A group inside another is in
	// its parent's.
	WorkspaceID string
	// Path makes it a folder: new sessions and schedules in it start there.
	// "" is a group, which has no path.
	Path string
	// ParentID is the group it's inside ("" at the top). Groups nest two
	// levels: a group with children is never inside another.
	ParentID string
	// JobID makes it a schedule group: it holds only that scheduled job's
	// runs. Nothing moves in or out of it; runs leave it by being archived.
	JobID string
	// WorktreeSetup is a folder's command run in each new worktree made
	// from it, before its agent starts ("" for none: its workspace's).
	WorktreeSetup string
	// FanOut makes it a fan-out: one prompt run in several harnesses. Only
	// running its prompt in another harness adds a session to it; a session
	// moved out leaves it for good.
	FanOut     *FanOut
	SortKey    int
	CreatedAt  time.Time
	ArchivedAt time.Time
}

// FanOut is what a fan-out group keeps: its prompt, the folder its sessions
// start from, whether each gets its own worktree, and how each of its
// sessions started.
type FanOut struct {
	Prompt   string `json:"prompt"`
	Dir      string `json:"dir"`
	Worktree bool   `json:"worktree,omitempty"`
	// WorktreeFolder is where its worktrees go, as worktrees.folder says
	// ("beside", "inside" or a folder): "" is that setting's.
	WorktreeFolder string `json:"worktree_folder,omitempty"`
	// Runs are its sessions, oldest first: one for each session still in it.
	Runs []FanOutRun `json:"runs,omitempty"`
}

// FanOutRun is one of a fan-out's sessions: the harness it runs in, and the
// settings it started with in place of its harness's.
type FanOutRun struct {
	SessionID   string              `json:"session_id"`
	HarnessID   string              `json:"harness_id,omitempty"`
	HarnessKind string              `json:"harness_kind,omitempty"`
	Settings    map[string][]string `json:"settings,omitempty"`
}

// DefaultWorkspace is the default workspace's id. Every host has one: it
// holds what has no other workspace, and it can't be archived.
const DefaultWorkspace = "local"

// Workspace is the top level: it holds groups, folders and the sessions in
// no group. With a Path, new groups and sessions in it start there.
type Workspace struct {
	ID string
	// Host is the Remote host it's on, for a host's tree; "" for this
	// machine's. Ids are unique only within their host.
	Host        string
	Name        string
	Description string
	Path        string
	Links       []Link
	// WorktreeSetup is the command run in each new worktree made from
	// inside it, before its agent starts, unless a folder has its own ("" for
	// none: config's worktrees.setup).
	WorktreeSetup string
	SortKey       int
	CreatedAt     time.Time
	ArchivedAt    time.Time
}

// Link is a workspace's link, to its docs or repos. Name is optional.
type Link struct {
	Name string `json:"name,omitempty"`
	URL  string `json:"url"`
}

// IsDefault says whether w is its host's default workspace.
func (w *Workspace) IsDefault() bool { return w.ID == DefaultWorkspace }

// IsFolder says whether g is a folder: a group with a path.
func (g *Group) IsFolder() bool { return g.Path != "" }

// IsSchedule says whether g is a schedule group: one job's runs.
func (g *Group) IsSchedule() bool { return g.JobID != "" }

// IsFanOut says whether g is a fan-out: one prompt run in several harnesses.
func (g *Group) IsFanOut() bool { return g.FanOut != nil }

// Group kinds, as Kind says them.
const (
	GroupPlain    = "group"
	GroupFolder   = "folder"
	GroupSchedule = "schedule"
	GroupFanOut   = "fanout"
)

// Kind is g's kind: a folder, a schedule group, a fan-out, or a group.
func (g *Group) Kind() string {
	switch {
	case g.IsFolder():
		return GroupFolder
	case g.IsSchedule():
		return GroupSchedule
	case g.IsFanOut():
		return GroupFanOut
	}
	return GroupPlain
}

// KindMark is how text clients show g's kind: ▤ for a folder, ◷ for a
// schedule group, ⋔ for a fan-out, ● for a group.
func (g *Group) KindMark() string {
	switch {
	case g.IsFolder():
		return "▤"
	case g.IsSchedule():
		return "◷"
	case g.IsFanOut():
		return "⋔"
	}
	return "●"
}

// ViewState is how a client shows the list. Each client keeps its own: the
// daemon keeps none.
type ViewState struct {
	Mode         string // "groups" | "list"
	Sort         string // "created" | "name" | "activity" | "status" | "cwd"
	Desc         bool
	Filter       string
	ShowArchived bool
	// Collapsed are the collapsed groups' ids.
	Collapsed []string `json:",omitempty"`
}

// IsCollapsed reports whether group id is collapsed in this view.
func (vs ViewState) IsCollapsed(id string) bool { return slices.Contains(vs.Collapsed, id) }

// IsTerminal reports whether s is a terminal session. It may have an agent
// running in it, typed by the user, whose status it then shows.
func (s *Session) IsTerminal() bool { return s.HarnessKind == HarnessTerminal }

// IsAntigravity reports whether s runs Antigravity's CLI. It can't be told its
// conversation id up front, and Claude's listing never shows it.
func (s *Session) IsAntigravity() bool { return s.HarnessKind == HarnessAntigravity }

// TakeAgentEvent reports whether a terminal should apply an event from an
// agent running in it, and adopts that agent if it has none. The last agent to
// start wins, so a second one in the same terminal can't confuse the first.
func (s *Session) TakeAgentEvent(e Event, pid int) bool {
	if s.Status == StatusArchived || s.Stopped() || (!e.Time.IsZero() && e.Time.Before(s.LastEventAt)) {
		return false
	}
	switch {
	case s.ClaudeSessionID == "":
		if e.Kind == HookSessionEnd {
			return false
		}
		s.ClaudeSessionID = e.SessionID
	case e.SessionID != s.ClaudeSessionID && e.Kind != HookSessionStart:
		return false
	}
	if pid > 0 {
		s.Pid = pid
	}
	return true
}

// FollowConversation reports whether a hosted session should apply an event from
// the agent it runs, and moves it to that event's conversation if it's a new one.
// Claude changes its session id on /clear and the like, and the session stays the
// same. A late event from an earlier conversation is dropped.
func (s *Session) FollowConversation(e Event) bool {
	if e.SessionID == "" || e.SessionID == s.ClaudeSessionID {
		return true
	}
	if slices.Contains(s.ClaudeHistory, e.SessionID) {
		return false
	}
	switch e.Kind {
	case HookSessionStart:
		return true // Apply adopts its id
	case HookSessionEnd:
		return false
	}
	if s.ClaudeSessionID != "" {
		s.ClaudeHistory = append(s.ClaudeHistory, s.ClaudeSessionID)
	}
	s.ClaudeSessionID = e.SessionID
	return true
}

// EndAgent returns a terminal to its own status once its agent has gone. The
// conversation isn't the terminal's, so nothing of it stays.
func (s *Session) EndAgent() {
	s.Status, s.StatusDetail = StatusRunning, ""
	s.ClaudeSessionID, s.ClaudeHistory, s.TranscriptPath, s.Pid, s.Subagents = "", nil, "", 0, nil
	if s.NameSource == NameAuto {
		s.Name, s.NameSource = "", ""
	}
}

// NeedsResume reports whether a view must resume s before it can show it: it's
// stopped (its host is gone), with a conversation to resume.
func (s *Session) NeedsResume() bool { return s.ClaudeSessionID != "" && s.Stopped() }

// Stopped reports whether s's Claude process isn't running by design:
// paused (reboot, idle stop, claude stop) or finished by the user.
// OnHost reports whether s runs on a Remote host: added here from one, and
// used through it. Nothing on this machine runs it.
func (s *Session) OnHost() bool { return s.Host != "" }

func (s *Session) Stopped() bool { return s.Status == StatusPaused || s.Status == StatusFinished }

// Ref names s on a command line: its id.
func (s *Session) Ref() string { return s.ID }

// Title is how clients name w: this machine's default as "studio (local)", a
// host's as "studio (remote)", and a host's other workspaces with their host,
// "Work · studio".
func (w *Workspace) Title() string {
	switch {
	case w.IsDefault() && w.Host == "":
		return w.Name + " (local)"
	case w.IsDefault():
		return w.Name + " (remote)"
	case w.Host != "":
		return w.Name + " · " + w.Host
	}
	return w.Name
}

// InWorkspace is what's in workspace id on host: its sessions and groups,
// in their order.
func InWorkspace(sessions []*Session, groups []*Group, host, id string) ([]*Session, []*Group) {
	var ss []*Session
	for _, s := range sessions {
		if s.Host == host && s.WorkspaceID == id {
			ss = append(ss, s)
		}
	}
	var gs []*Group
	for _, g := range groups {
		if g.Host == host && g.WorkspaceID == id {
			gs = append(gs, g)
		}
	}
	return ss, gs
}

// Sub-agent statuses.
const (
	SubagentRunning = "running"
	SubagentDone    = "done"
	// SubagentStopped: you stopped it, or its session ended before it finished.
	SubagentStopped = "stopped"
)

// Subagent is a sub-agent a session's agent started: Claude's Agent tool. It
// runs inside the agent's own process, so it has no terminal: only a
// transcript (session.transcript with its id as Agent).
type Subagent struct {
	ID          string    `json:"id"`
	Description string    `json:"description,omitempty"`
	Type        string    `json:"type,omitempty"` // general-purpose, Explore and so on
	Status      string    `json:"status"`
	StartedAt   time.Time `json:"started_at,omitzero"`
	// ToolID is the Agent call that started it, in its session's transcript.
	ToolID string `json:"tool_id,omitempty"`
}
