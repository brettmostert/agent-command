package ipc

import (
	"cmp"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
)

// The wire types: what clients see of a session, a group and the view. They
// follow the wire conventions (snake_case names, RFC 3339 times, values that
// aren't set left out, string ids) and are mapped from internal/core, so a
// change there can't change the protocol by accident. testdata/wire holds
// what they look like, and every client's tests decode it.

// Session is a session as clients see it.
type Session struct {
	// Type is EntitySession: every entity says its type (design 7.1).
	Type        string `json:"type"`
	ID          string `json:"id"`
	Name        string `json:"name"`
	Description string `json:"description,omitempty"`
	// GroupID is its group; none when it's in no group. Parent is the set
	// it's in, else its group, else none. Order is its place in a set (from
	// 1), 0 outside one.
	GroupID string `json:"group_id,omitempty"`
	// WorkspaceID is the workspace it's in: its group's, when it's in one.
	WorkspaceID string          `json:"workspace_id,omitempty"`
	Parent      string          `json:"parent,omitempty"`
	Order       int             `json:"order,omitempty"`
	NameSource  core.NameSource `json:"name_source,omitempty"`
	Cwd         string          `json:"cwd"`
	// ClaudeSessionID is the agent's own conversation id, once known.
	ClaudeSessionID string   `json:"claude_session_id,omitempty"`
	ClaudeHistory   []string `json:"claude_history,omitempty"`
	TranscriptPath  string   `json:"transcript_path,omitempty"`
	// Subagents are its current conversation's sub-agents, oldest first.
	Subagents    []core.Subagent `json:"subagents,omitempty"`
	Status       core.Status     `json:"status"`
	StatusDetail string          `json:"status_detail,omitempty"`
	Unseen       bool            `json:"unseen,omitempty"`
	// Kind is always "hosted". Clients show only hosted sessions.
	Kind        core.Kind `json:"kind"`
	HarnessKind string    `json:"harness_kind"`
	HarnessID   string    `json:"harness_id,omitempty"`
	// HarnessName is its harness's name, as its own machine has it ("Work"),
	// or its kind's title ("Claude", "Terminal") when that harness is gone.
	HarnessName string `json:"harness_name"`
	Pid         int    `json:"pid,omitempty"`
	Remote      bool   `json:"remote,omitempty"`
	Host        string `json:"host,omitempty"`
	RemoteID    string `json:"remote_id,omitempty"`
	HostGone    bool   `json:"host_gone,omitempty"`
	JobID       string `json:"job_id,omitempty"`
	// Worktree is the git worktree acmd made for it, removed when it's
	// deleted unless it has changes.
	Worktree string `json:"worktree,omitempty"`
	// ParentSession is the session that started it (acmd new inside it), on
	// the same host; none when nothing did. Parent is its set or group.
	ParentSession string    `json:"parent_session,omitempty"`
	CreatedAt     time.Time `json:"created_at,omitzero"`
	LastEventAt   time.Time `json:"last_event_at,omitzero"`
	StatusSince   time.Time `json:"status_since,omitzero"`
	ArchivedAt    time.Time `json:"archived_at,omitzero"`
	// Attention is why it needs you, if it does.
	Attention *Attention `json:"attention,omitempty"`
	// What it runs, its name to show, and what can be done with it (core/caps.go).
	Agent        string   `json:"agent,omitempty"`
	DisplayName  string   `json:"display_name,omitempty"`
	Capabilities []string `json:"capabilities,omitempty"`
	// Only in session.list with resumable: the git branch its agent last
	// recorded, and whether the agent reports it live, maybe in another
	// terminal (resuming it puts a second process on it).
	Branch    string `json:"branch,omitempty"`
	AgentLive bool   `json:"agent_live,omitempty"`
}

// Attention is why a session needs you, and how urgently: Rank 1 is the most
// urgent. Clients show a reason they don't know generically.
type Attention struct {
	Rank   int       `json:"rank"`
	Reason string    `json:"reason"`
	Since  time.Time `json:"since,omitzero"`
}

// Group is a group of sessions.
type Group struct {
	ID   string `json:"id"`
	Type string `json:"type"` // "group"
	Name string `json:"name"`
	// Color is one of the color names (blue, magenta, cyan, yellow, green, red).
	Color string `json:"color,omitempty"`
	// Order is where you put it among the groups.
	Order int `json:"order,omitempty"`
	// Path makes it a folder: new sessions and schedules in it start there.
	// None: it's a group, which has no path.
	Path string `json:"path,omitempty"`
	// Parent is the group it's inside (design 7.7); none at the top.
	Parent string `json:"parent,omitempty"`
	// WorkspaceID is the workspace it's in. A group inside another is in its
	// parent's. Parent stays a group: a top-level group names its workspace
	// here, not as its parent.
	WorkspaceID string `json:"workspace_id,omitempty"`
	// JobID makes it a schedule group: it holds only that scheduled job's
	// runs, and its name is the job's. Nothing moves in or out of it.
	JobID string `json:"job_id,omitempty"`
	// WorktreeSetup is a folder's command run in each new worktree made
	// from it, before its agent starts.
	WorktreeSetup string `json:"worktree_setup,omitempty"`
	// Kind says what it is: group, folder, schedule or fanout.
	Kind string `json:"kind"`
	// FanOut makes it a fan-out: one prompt run in several harnesses, with
	// its prompt, folder, worktree choice and each session's harness and
	// settings. Only running its prompt in another harness adds a session.
	FanOut     *core.FanOut `json:"fanout,omitempty"`
	CreatedAt  time.Time    `json:"created_at,omitzero"`
	ArchivedAt time.Time    `json:"archived_at,omitzero"`
	// Host is the Remote host a group is on, for a host's tree; "" for this
	// machine's.
	Host string `json:"host,omitempty"`
}

// EntityWorkspace is a Workspace's type.
const EntityWorkspace = "workspace"

// Workspace is the top level: it holds groups, folders and the sessions in
// no group.
type Workspace struct {
	ID   string `json:"id"`
	Type string `json:"type"` // EntityWorkspace
	Name string `json:"name"`
	// Description says what it's for.
	Description string `json:"description,omitempty"`
	// Path is where new groups and sessions in it start, when nothing
	// closer says. None: it's virtual.
	Path string `json:"path,omitempty"`
	// Links are its links, to docs or repos, each with an optional name.
	Links []core.Link `json:"links,omitempty"`
	// WorktreeSetup is the command run in each new worktree made from
	// inside it, unless its folder has its own.
	WorktreeSetup string `json:"worktree_setup,omitempty"`
	// Default: its host's default workspace. There's always one, and it
	// can't be archived.
	Default bool `json:"default,omitempty"`
	// Order is where you put it among the workspaces.
	Order      int       `json:"order,omitempty"`
	CreatedAt  time.Time `json:"created_at,omitzero"`
	ArchivedAt time.Time `json:"archived_at,omitzero"`
	// Host is the Remote host it's on, for a host's tree; "" for this
	// machine's.
	Host string `json:"host,omitempty"`
}

// WorkspaceOf is w on the wire.
func WorkspaceOf(w *core.Workspace) *Workspace {
	return &Workspace{ID: w.ID, Type: EntityWorkspace, Name: w.Name, Description: w.Description, Path: w.Path, Links: w.Links,
		WorktreeSetup: w.WorktreeSetup, Default: w.IsDefault(), Order: w.SortKey, CreatedAt: w.CreatedAt, ArchivedAt: w.ArchivedAt, Host: w.Host}
}

// WorkspacesOf is ws on the wire.
func WorkspacesOf(ws []*core.Workspace) []*Workspace {
	out := make([]*Workspace, 0, len(ws))
	for _, w := range ws {
		out = append(out, WorkspaceOf(w))
	}
	return out
}

// Core is the workspace as internal/core has it.
func (w *Workspace) Core() *core.Workspace {
	return &core.Workspace{ID: w.ID, Host: w.Host, Name: w.Name, Description: w.Description, Path: w.Path, Links: w.Links,
		WorktreeSetup: w.WorktreeSetup, SortKey: w.Order, CreatedAt: w.CreatedAt, ArchivedAt: w.ArchivedAt}
}

// CoreWorkspaces are the snapshot's workspaces as internal/core has them.
func (s Snapshot) CoreWorkspaces() []*core.Workspace {
	out := make([]*core.Workspace, 0, len(s.Workspaces))
	for _, w := range s.Workspaces {
		out = append(out, w.Core())
	}
	return out
}

// SessionOf is s on the wire.
func SessionOf(s *core.Session) *Session {
	if s == nil {
		return nil
	}
	w := &Session{
		Type: EntitySession, ID: s.ID, Name: s.Name, Description: s.Description, GroupID: s.GroupID, WorkspaceID: s.WorkspaceID, Parent: s.GroupID,
		NameSource: s.NameSource, Cwd: s.Cwd, ClaudeSessionID: s.ClaudeSessionID, ClaudeHistory: s.ClaudeHistory,
		TranscriptPath: s.TranscriptPath, Subagents: s.Subagents, Status: s.Status, StatusDetail: s.StatusDetail, Unseen: s.Unseen,
		Kind: s.Kind, HarnessKind: s.HarnessKind, HarnessID: s.HarnessID, Pid: s.Pid, Remote: s.Remote, Host: s.Host,
		RemoteID: s.RemoteID, HostGone: s.HostGone, JobID: s.JobID, Worktree: s.Worktree, ParentSession: s.ParentSession,
		CreatedAt: s.CreatedAt, LastEventAt: s.LastEventAt, StatusSince: s.StatusSince, ArchivedAt: s.ArchivedAt,
		HarnessName: cmp.Or(s.HarnessName, core.KindTitle(s.HarnessKind)),
		Agent:       s.Agent(), DisplayName: s.DisplayName(), Capabilities: s.Capabilities(),
	}
	if s.SetID != "" {
		w.Parent, w.Order = s.SetID, s.SetOrder
	}
	if a := s.Attention(); a != nil {
		w.Attention = &Attention{Rank: a.Rank, Reason: a.Reason, Since: a.Since}
	}
	return w
}

// Core is the session back as internal/core has it, for the CLI's layout and
// actions.
func (w *Session) Core() *core.Session {
	if w == nil {
		return nil
	}
	s := &core.Session{
		ID: w.ID, Name: w.Name, Description: w.Description, GroupID: w.GroupID, WorkspaceID: w.WorkspaceID, NameSource: w.NameSource,
		Cwd: w.Cwd, ClaudeSessionID: w.ClaudeSessionID, ClaudeHistory: w.ClaudeHistory,
		TranscriptPath: w.TranscriptPath, Subagents: w.Subagents, Status: w.Status, StatusDetail: w.StatusDetail, Unseen: w.Unseen,
		Kind: w.Kind, HarnessKind: w.HarnessKind, HarnessID: w.HarnessID, HarnessName: w.HarnessName, Pid: w.Pid,
		Remote: w.Remote, Host: w.Host, RemoteID: w.RemoteID, HostGone: w.HostGone, JobID: w.JobID, Worktree: w.Worktree, ParentSession: w.ParentSession,
		CreatedAt: w.CreatedAt, LastEventAt: w.LastEventAt, StatusSince: w.StatusSince, ArchivedAt: w.ArchivedAt,
	}
	if w.Order > 0 {
		s.SetID, s.SetOrder = w.Parent, w.Order
	}
	return s
}

// SessionsOf is ss on the wire.
func SessionsOf(ss []*core.Session) []*Session {
	out := make([]*Session, 0, len(ss))
	for _, s := range ss {
		out = append(out, SessionOf(s))
	}
	return out
}

// GroupOf is g on the wire.
func GroupOf(g *core.Group) *Group {
	return &Group{ID: g.ID, Type: "group", Kind: g.Kind(), Host: g.Host, Name: g.Name, Color: g.Color, Order: g.SortKey, Path: g.Path, Parent: g.ParentID,
		WorkspaceID: g.WorkspaceID, JobID: g.JobID, WorktreeSetup: g.WorktreeSetup, FanOut: g.FanOut, CreatedAt: g.CreatedAt, ArchivedAt: g.ArchivedAt}
}

// GroupsOf is gs on the wire.
func GroupsOf(gs []*core.Group) []*Group {
	out := make([]*Group, 0, len(gs))
	for _, g := range gs {
		out = append(out, GroupOf(g))
	}
	return out
}

// Core is the group as internal/core has it.
func (g *Group) Core() *core.Group {
	return &core.Group{ID: g.ID, Host: g.Host, Name: g.Name, Color: g.Color, SortKey: g.Order, Path: g.Path, ParentID: g.Parent,
		WorkspaceID: g.WorkspaceID, JobID: g.JobID, WorktreeSetup: g.WorktreeSetup, FanOut: g.FanOut,
		CreatedAt: g.CreatedAt, ArchivedAt: g.ArchivedAt}
}

// CoreSessions are the snapshot's sessions as internal/core has them.
func (s Snapshot) CoreSessions() []*core.Session {
	out := make([]*core.Session, 0, len(s.Sessions))
	for _, w := range s.Sessions {
		out = append(out, w.Core())
	}
	return out
}

// CoreGroups are the snapshot's groups as internal/core has them.
func (s Snapshot) CoreGroups() []*core.Group {
	out := make([]*core.Group, 0, len(s.Groups))
	for _, g := range s.Groups {
		out = append(out, g.Core())
	}
	return out
}
