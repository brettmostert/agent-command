package daemon

import (
	"context"
	"testing"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// A session started from inside another (acmd new in it) keeps that one as
// its parent, and starts in its parent's group unless it's given a place.
func TestAChildStartsInItsParentsGroup(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	api, err := d.store.CreateGroup(ctx, "", "API", "blue")
	must(t, err)
	parent, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessClaude, GroupID: api.ID})
	must(t, err)

	child, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessClaude, Parent: parent.ID})
	must(t, err)
	if child.ParentSession != parent.ID || child.GroupID != api.ID {
		t.Fatalf("child: parent %q, group %q; want %s in %s", child.ParentSession, child.GroupID, parent.ID, api.ID)
	}
	if got := ipc.SessionOf(child).ParentSession; got != parent.ID {
		t.Errorf("on the wire: parent_session %q", got)
	}

	// A group given wins, and so does a workspace.
	docs, err := d.store.CreateGroup(ctx, "", "Docs", "green")
	must(t, err)
	there, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal, Parent: parent.ID, GroupID: docs.ID})
	must(t, err)
	if there.GroupID != docs.ID || there.ParentSession != parent.ID {
		t.Errorf("given a group: group %q, parent %q", there.GroupID, there.ParentSession)
	}
	ws := &core.Workspace{Name: "Personal"}
	must(t, d.store.CreateWorkspace(ctx, ws))
	loose, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal, Parent: parent.ID, WorkspaceID: ws.ID})
	must(t, err)
	if loose.GroupID != "" || loose.WorkspaceID != ws.ID {
		t.Errorf("given a workspace: group %q, workspace %q", loose.GroupID, loose.WorkspaceID)
	}

	// Without a parent, nothing changes.
	plain, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal})
	must(t, err)
	if plain.ParentSession != "" || plain.GroupID != "" {
		t.Errorf("no parent: %q in %q", plain.ParentSession, plain.GroupID)
	}
}

// A child of a scheduled run starts where the run's schedule group sits:
// only the job's runs go in it.
func TestAChildOfAScheduledRunGoesWhereItsGroupIs(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	ops, err := d.store.CreateGroup(ctx, "", "Ops", "green")
	must(t, err)
	j := folderJob(t.TempDir())
	j.GroupID = ops.ID
	job := mustSave(t, d, j)
	run := runNow(t, d, job.ID)

	child, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal, Parent: run.ID})
	must(t, err)
	if child.GroupID != ops.ID || child.ParentSession != run.ID || child.JobID != "" {
		t.Errorf("child of a run: group %q (want %s), parent %q, job %q", child.GroupID, ops.ID, child.ParentSession, child.JobID)
	}
}

// The parent must be a session on this machine.
func TestAChildNeedsAParentHere(t *testing.T) {
	d, fh, _, _ := jobDaemon(t)
	ctx := context.Background()
	_, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal, Parent: "nope"})
	wantRefused(t, "an unknown parent", err, "no session nope to be its parent")

	far := &core.Session{Name: "far", Cwd: "/r", Status: core.StatusDone, HarnessKind: core.HarnessClaude, Kind: core.KindHosted, Host: "studio", RemoteID: "r1"}
	must(t, d.store.CreateSession(ctx, far))
	_, err = d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal, Parent: far.ID})
	wantRefused(t, "a parent on a host", err, "runs on studio")
	if n := len(fh.requests()); n != 0 {
		t.Errorf("%d sessions started", n)
	}
}

// An archived parent's group isn't where its child goes: the child is still
// linked to it.
func TestAChildOfAnArchivedSessionStartsAtTheTop(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	api, err := d.store.CreateGroup(ctx, "", "API", "blue")
	must(t, err)
	parent, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal, GroupID: api.ID})
	must(t, err)
	parent.Status = core.StatusArchived
	must(t, d.store.UpdateSession(ctx, parent))
	child, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal, Parent: parent.ID})
	must(t, err)
	if child.GroupID != "" || child.ParentSession != parent.ID {
		t.Errorf("child of an archived session: group %q, parent %q", child.GroupID, child.ParentSession)
	}
}
