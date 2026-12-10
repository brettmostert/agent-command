package daemon

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"strings"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/errcode"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/store"
	"github.com/brettmostert/agent-command/internal/term"
	"github.com/brettmostert/agent-command/internal/transcript"
)

// takeOver continues session req.From's work in another session: Into, or a
// new one in req's harness, started in From's folder beside it. The taker gets
// a prompt to read From's transcript and what was kept with it, sum it up,
// and ask before it carries on. It returns the taker.
func (d *Daemon) takeOver(ctx context.Context, req ipc.TakeOverRequest) (*core.Session, error) {
	d.mu.Lock()
	from, err := d.takeOverFrom(ctx, req.From)
	if err != nil {
		d.mu.Unlock()
		return nil, err
	}
	var into *core.Session
	if req.Into != "" {
		if into, err = d.takeOverInto(ctx, req); err != nil {
			d.mu.Unlock()
			return nil, err
		}
	}
	h := handover{from: from, screen: term.Running(d.cfg.Paths.HostSocket(from.ID)), stored: transcript.StoredBeside(from.TranscriptPath)}
	if w, err := d.store.Workspace(ctx, from.WorkspaceID); err == nil && (w.Description != "" || len(w.Links) > 0) {
		h.workspace = w
	}
	taken := d.namesIn(ctx, from.GroupID, from.WorkspaceID)
	d.mu.Unlock()

	prompt := takeOverPrompt(h)
	if into != nil {
		if err := d.sendFanOutPrompt(ctx, into, prompt); err != nil {
			return nil, err
		}
		d.mu.Lock()
		defer d.mu.Unlock()
		if now, err := d.store.Session(ctx, into.ID); err == nil {
			into = now
		}
		return into, nil
	}
	hr, err := d.newHarness(ctx, req.HarnessID, req.HarnessKind)
	if err != nil {
		return nil, err
	}
	if hr == nil {
		return nil, invalid("a terminal can't take over: pick an agent's harness")
	}
	var remote *bool // as new sessions are, unless a client of Hosting needs to see it
	if from.Remote {
		remote = &from.Remote
	}
	return d.newSession(ctx, ipc.NewRequest{
		Cwd: from.Cwd, HarnessID: hr.ID, GroupID: from.GroupID, WorkspaceID: from.WorkspaceID,
		Name:        uniqueName(nameOf(from), taken),
		Description: "Takes over from " + quote(nameOf(from)),
		Prompt:      prompt, SetWith: from.ID, Remote: remote,
	})
}

// takeOverFrom is the session to take over from, which must be an agent's
// with a transcript (d.mu is held).
func (d *Daemon) takeOverFrom(ctx context.Context, id string) (*core.Session, error) {
	if id == "" {
		return nil, badRequest("say which session to take over from")
	}
	s, err := d.store.Session(ctx, id)
	switch {
	case errors.Is(err, store.ErrNotFound):
		return nil, coded(errcode.NotFound, "there's no session %s to take over from", id)
	case err != nil:
		return nil, err
	case s.IsTerminal():
		return nil, invalid("%s is a terminal: there's no agent's work to take over", quote(nameOf(s)))
	case s.OnHost():
		return nil, invalid("%s runs on %s: take it over there", quote(nameOf(s)), s.Host)
	case s.TranscriptPath == "":
		return nil, invalid("%s has no transcript yet: its agent hasn't said where it keeps one", quote(nameOf(s)))
	}
	return s, nil
}

// takeOverInto is req's taker, a session that can take a prompt now (d.mu is
// held).
func (d *Daemon) takeOverInto(ctx context.Context, req ipc.TakeOverRequest) (*core.Session, error) {
	if req.HarnessID != "" || req.HarnessKind != "" {
		return nil, badRequest("a take-over goes into a session you have, or a new one in a harness, not both")
	}
	if req.Into == req.From {
		return nil, invalid("a session can't take over from itself")
	}
	s, err := d.store.Session(ctx, req.Into)
	switch {
	case errors.Is(err, store.ErrNotFound):
		return nil, coded(errcode.NotFound, "there's no session %s to take over", req.Into)
	case err != nil:
		return nil, err
	}
	if why := whyNoPrompt(s); why != "" {
		return nil, invalid("%s can't take over: %s", quote(nameOf(s)), why)
	}
	return s, nil
}

// namesIn is the names taken in a group, or a workspace's No group, in lower
// case (d.mu is held).
func (d *Daemon) namesIn(ctx context.Context, groupID, workspaceID string) map[string]bool {
	taken := map[string]bool{}
	all, err := d.store.Sessions(ctx, false)
	if err != nil {
		return taken
	}
	for _, s := range all {
		if s.GroupID == groupID && (groupID != "" || s.WorkspaceID == workspaceID) {
			taken[strings.ToLower(s.Name)] = true
		}
	}
	return taken
}

// handover is what a take-over's prompt tells the taker about the session it
// takes over from.
type handover struct {
	from *core.Session
	// workspace is from's, when it has a description or links.
	workspace *core.Workspace
	// screen: from's terminal is still open, so acmd screen shows where it
	// stopped.
	screen bool
	stored []transcript.Stored
}

// takeOverPrompt is the prompt a take-over sends the taker.
func takeOverPrompt(h handover) string {
	s := h.from
	var b strings.Builder
	fmt.Fprintf(&b, "Take over from another session. It stopped before it finished, perhaps because its harness ran out of usage.\n\n")
	fmt.Fprintf(&b, "The session: %s (acmd session %s), %s, in %s.\n", quote(nameOf(s)), s.ID, core.AgentApp(s.HarnessKind), s.Cwd)
	if s.Description != "" {
		fmt.Fprintf(&b, "Its description: %s\n", s.Description)
	}
	fmt.Fprintf(&b, "\nRead its transcript first: `acmd transcript %s` prints it oldest first, with one line for each tool it ran. "+
		"Add --full for each tool's input and output, or --lines 200 for only the end. The raw file is %s\n", s.ID, s.TranscriptPath)

	var more []string
	for _, a := range s.Subagents {
		what := cmp.Or(a.Description, a.Type, a.ID)
		more = append(more, fmt.Sprintf("Its sub-agent %s: `acmd transcript %s --agent %s`", quote(what), s.ID, a.ID))
	}
	if h.screen {
		more = append(more, fmt.Sprintf("Its last screen, which shows where it stopped: `acmd screen %s --lines 60`", s.ID))
	}
	for _, x := range h.stored {
		more = append(more, x.What+": "+x.Path)
	}
	if w := h.workspace; w != nil {
		line := "Its workspace, " + quote(w.Name)
		if w.Description != "" {
			line += ": " + w.Description
		}
		if len(w.Links) > 0 {
			links := make([]string, len(w.Links))
			for i, l := range w.Links {
				links[i] = strings.TrimSpace(l.Name + " " + l.URL)
			}
			line += ". Its links: " + strings.Join(links, ", ")
		}
		more = append(more, line)
	}
	if len(more) > 0 {
		b.WriteString("\nThen read what else it left:\n")
		for _, m := range more {
			b.WriteString("- " + m + "\n")
		}
	}
	b.WriteString(`
Then:
1. Find its goal, what it did, what was decided, and where it stopped.
2. Check what it worked from: the plans and docs it wrote or read, the tickets and pull requests it mentions, and the state of the repository (branch, uncommitted changes, recent commits).
3. Tell me, briefly: the goal, what's done, what's left, the decisions made, and the next step.
4. Ask me whether to continue where it left off. Change nothing until I say yes.`)
	return b.String()
}
