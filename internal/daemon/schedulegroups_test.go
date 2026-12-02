package daemon

import (
	"context"
	"strings"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// scheduleGroupOf is job id's live schedule group.
func scheduleGroupOf(t *testing.T, d *Daemon, id string) *core.Group {
	t.Helper()
	g, err := d.store.JobGroup(context.Background(), id)
	if err != nil {
		t.Fatalf("no schedule group: %v", err)
	}
	return g
}

// runNow runs job id and returns its session. A last run still starting
// is taken as done, so this one isn't skipped.
func runNow(t *testing.T, d *Daemon, id string) *core.Session {
	t.Helper()
	ctx := context.Background()
	if runs, _ := d.store.JobRuns(ctx, id, 1); len(runs) == 1 && runs[0].SessionID != "" {
		if last, err := d.store.Session(ctx, runs[0].SessionID); err == nil && busy(last.Status) {
			last.Status = core.StatusDone
			must(t, d.store.UpdateSession(ctx, last))
		}
	}
	run, err := d.runJobNow(ctx, id)
	if err != nil || run.Result != core.RunStarted {
		t.Fatalf("run: %+v %v", run, err)
	}
	s, err := d.store.Session(context.Background(), run.SessionID)
	must(t, err)
	return s
}

func wantRefused(t *testing.T, what string, err error, says string) {
	t.Helper()
	if err == nil || !strings.Contains(err.Error(), says) {
		t.Errorf("%s: %v, want it refused (%q)", what, err, says)
	}
}

// A job's schedule group is made with it, named after it, and sits where its
// Group says. The group is where the job's Group is read from.
func TestJobScheduleGroup(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	ops, err := d.store.CreateGroup(ctx, "", "Ops", "green")
	must(t, err)
	inner, err := d.createGroup(ctx, "", "Inner", "", "", ops.ID)
	must(t, err)

	j := folderJob(t.TempDir())
	j.GroupID = ops.ID
	job := mustSave(t, d, j)
	g := scheduleGroupOf(t, d, job.ID)
	if !g.IsSchedule() || g.Name != "Morning brief" || g.ParentID != ops.ID || g.Color != "green" || job.GroupID != ops.ID {
		t.Fatalf("schedule group %+v, job's group %q", g, job.GroupID)
	}
	// A plain group may share a job's name: the job's name needn't be unique.
	if _, err := d.store.CreateGroup(ctx, "", "Morning brief", ""); err != nil {
		t.Errorf("a group named like a job: %v", err)
	}

	// Renaming the job renames its group; a new Group moves it, to the top too.
	job.Name, job.GroupID = "Evening brief", ""
	job = mustSave(t, d, *job)
	if g := scheduleGroupOf(t, d, job.ID); g.Name != "Evening brief" || g.ParentID != "" || job.GroupID != "" {
		t.Errorf("edited: %+v, job's group %q", g, job.GroupID)
	}

	// Groups nest two levels, and a schedule group holds only runs.
	for name, tc := range map[string]struct{ group, says string }{
		"nested":   {inner.ID, "inside another group"},
		"schedule": {g.ID, "another job's schedule group"},
		"gone":     {"nope", "gone"},
	} {
		bad := *job
		bad.GroupID = tc.group
		if check := d.checkJob(ctx, &bad); !strings.Contains(check.Errors["group"], tc.says) {
			t.Errorf("%s: %v", name, check.Errors)
		}
	}

	// Moving the schedule group moves the job's Group.
	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutGroupNest, GroupID: g.ID, ParentID: ops.ID})
	must(t, err)
	if moved, _ := d.store.Job(ctx, job.ID); moved.GroupID != ops.ID {
		t.Errorf("moved: the job's group is %q", moved.GroupID)
	}
}

// Nothing goes into a schedule group, and nothing comes out, but its runs.
func TestScheduleGroupRules(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	other, err := d.store.CreateGroup(ctx, "", "Other", "")
	must(t, err)
	job := mustSave(t, d, folderJob(t.TempDir()))
	g := scheduleGroupOf(t, d, job.ID)
	run := runNow(t, d, job.ID)
	if run.GroupID != g.ID {
		t.Fatalf("the run is in %q, not its schedule group", run.GroupID)
	}
	mine := &core.Session{Kind: core.KindHosted, HarnessKind: core.HarnessClaude, Status: core.StatusDone, GroupID: other.ID}
	must(t, d.store.CreateSession(ctx, mine))
	loose := &core.Session{Kind: core.KindHosted, HarnessKind: core.HarnessClaude, Status: core.StatusDone}
	must(t, d.store.CreateSession(ctx, loose))

	mut := func(m ipc.Mutation) error {
		_, err := d.mutate(ctx, m)
		return err
	}
	wantRefused(t, "move in", mut(ipc.Mutation{Kind: ipc.MutMove, GroupID: g.ID, LocalIDs: []string{mine.ID}}), "schedule group")
	wantRefused(t, "move out", mut(ipc.Mutation{Kind: ipc.MutMove, GroupID: other.ID, LocalIDs: []string{run.ID}}), "schedule group")
	wantRefused(t, "move out to the top", mut(ipc.Mutation{Kind: ipc.MutMove, LocalIDs: []string{run.ID}}), "schedule group")
	res, err := d.mutate(ctx, ipc.Mutation{Kind: ipc.MutMove, GroupID: g.ID, LocalIDs: []string{mine.ID, loose.ID}})
	if err != nil || len(res.(ipc.Results).Results) != 2 || res.(ipc.Results).Results[0].OK || res.(ipc.Results).Results[1].OK {
		t.Errorf("batch move in: %+v %v", res, err)
	}
	wantRefused(t, "rename", mut(ipc.Mutation{Kind: ipc.MutGroupRename, GroupID: g.ID, Text: "x"}), "rename the job")
	wantRefused(t, "delete", mut(ipc.Mutation{Kind: ipc.MutGroupDelete, GroupID: g.ID}), "delete its job")
	wantRefused(t, "folder", mut(ipc.Mutation{Kind: ipc.MutGroupPath, GroupID: g.ID, Path: t.TempDir()}), "edit the job")
	wantRefused(t, "nest in it", mut(ipc.Mutation{Kind: ipc.MutGroupNest, GroupID: other.ID, ParentID: g.ID}), "schedule group")
	wantRefused(t, "create in it", mut(ipc.Mutation{Kind: ipc.MutGroupCreate, Text: "Kid", ParentID: g.ID}), "schedule group")
	wantRefused(t, "a set with a run", mut(ipc.Mutation{Kind: ipc.MutSetCreate, LocalIDs: []string{run.ID, mine.ID}}), "schedule group")
	wantRefused(t, "a set from outside", mut(ipc.Mutation{Kind: ipc.MutSetCreate, LocalIDs: []string{mine.ID, run.ID}}), "schedule group")
	if s, _ := d.store.Session(ctx, run.ID); s.GroupID != g.ID {
		t.Errorf("the run left: %+v", s)
	}
	if s, _ := d.store.Session(ctx, mine.ID); s.GroupID != other.ID {
		t.Errorf("mine moved: %+v", s)
	}

	// Its color can change, and runs of the same job can make a set.
	must(t, mut(ipc.Mutation{Kind: ipc.MutGroupColor, GroupID: g.ID, Color: "red"}))
	second := runNow(t, d, job.ID)
	if _, err := d.mutate(ctx, ipc.Mutation{Kind: ipc.MutSetCreate, LocalIDs: []string{run.ID, second.ID}}); err != nil {
		t.Errorf("a set of two runs: %v", err)
	}

	// A new session asked for there, by a split or ⌘N, starts where the
	// group is instead.
	s, err := d.hostSession(ctx, ipc.NewRequest{GroupID: g.ID, Cwd: t.TempDir(), HarnessID: job.HarnessID})
	must(t, err)
	if s.GroupID != "" {
		t.Errorf("a new session went in %q", s.GroupID)
	}
}

// Archiving a schedule group archives its runs; the next run brings it back,
// at the top if its own group is archived too.
func TestArchivedScheduleGroupComesBack(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	ops, err := d.store.CreateGroup(ctx, "", "Ops", "")
	must(t, err)
	j := folderJob(t.TempDir())
	j.GroupID = ops.ID
	job := mustSave(t, d, j)
	g := scheduleGroupOf(t, d, job.ID)
	run := runNow(t, d, job.ID)

	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutGroupArchive, GroupID: g.ID})
	must(t, err)
	if s, _ := d.store.Session(ctx, run.ID); s.Status != core.StatusArchived {
		t.Errorf("its run: %s", s.Status)
	}
	next := runNow(t, d, job.ID)
	if back := scheduleGroupOf(t, d, job.ID); back.ID != g.ID || !back.ArchivedAt.IsZero() || back.ParentID != ops.ID || next.GroupID != g.ID {
		t.Errorf("back: %+v, run in %q", back, next.GroupID)
	}

	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutGroupArchive, GroupID: ops.ID})
	must(t, err)
	runNow(t, d, job.ID)
	if back := scheduleGroupOf(t, d, job.ID); !back.ArchivedAt.IsZero() || back.ParentID != "" {
		t.Errorf("its group archived: %+v", back)
	}
	if o, _ := d.store.Group(ctx, ops.ID); o.ArchivedAt.IsZero() {
		t.Error("the run brought back the job's group")
	}

	// A schedule group that's gone is made again.
	must(t, d.store.DeleteGroup(ctx, g.ID))
	again := runNow(t, d, job.ID)
	if made := scheduleGroupOf(t, d, job.ID); made.ID == g.ID || again.GroupID != made.ID {
		t.Errorf("remade: %+v, run in %q", made, again.GroupID)
	}
}

// Deleting a job archives its schedule group and its runs, and leaves the
// group a plain one.
func TestDeleteJobArchivesItsGroup(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	job := mustSave(t, d, folderJob(t.TempDir()))
	g := scheduleGroupOf(t, d, job.ID)
	run := runNow(t, d, job.ID)
	_, err := d.handleJob(ctx, ipc.Request{Op: ipc.OpJobDelete, Data: mustJSON(ipc.JobRef{ID: job.ID})})
	must(t, err)
	if _, err := d.store.Job(ctx, job.ID); err == nil {
		t.Error("the job is still there")
	}
	if s, _ := d.store.Session(ctx, run.ID); s.Status != core.StatusArchived || s.GroupID != g.ID {
		t.Errorf("its run: %+v", s)
	}
	if after, _ := d.store.Group(ctx, g.ID); after.ArchivedAt.IsZero() || after.IsSchedule() {
		t.Errorf("its group: %+v", after)
	}
	// A job with no group left deletes too.
	other := mustSave(t, d, folderJob(t.TempDir()))
	must(t, d.store.DeleteGroup(ctx, scheduleGroupOf(t, d, other.ID).ID))
	_, err = d.handleJob(ctx, ipc.Request{Op: ipc.OpJobDelete, Data: mustJSON(ipc.JobRef{ID: other.ID})})
	must(t, err)
	_, err = d.handleJob(ctx, ipc.Request{Op: ipc.OpJobDelete, Data: mustJSON(ipc.JobRef{ID: other.ID})})
	if err == nil {
		t.Error("deleted twice")
	}
}

// A job with auto-archive archives a run that finishes without needing you,
// and keeps one that stopped for you.
func TestAutoArchive(t *testing.T) {
	d, _, clk, _ := jobDaemon(t)
	ctx := context.Background()
	d.notify = newNotifier(config.Default().Notify)
	j := folderJob(t.TempDir())
	j.AutoArchive = true
	job := mustSave(t, d, j)
	if !job.AutoArchive {
		t.Fatal("auto-archive wasn't saved")
	}

	hook := func(s *core.Session, after time.Duration, name, payload string) {
		t.Helper()
		clk.set(clk.now().Add(after).Format("2006-01-02 15:04:05"))
		id := `{"session_id":"` + s.ClaudeSessionID + `"`
		if payload == "{}" {
			payload = id + "}"
		} else {
			payload = strings.Replace(payload, "{", id+",", 1)
		}
		must(t, d.ApplyHook(ctx, hookEvent(name, payload, clk.now(), ipc.HookContext{HostSession: s.ID})))
	}
	status := func(s *core.Session) core.Status {
		t.Helper()
		now, err := d.store.Session(ctx, s.ID)
		must(t, err)
		return now.Status
	}
	doneNotices := func() (n int) {
		for _, no := range d.notices() {
			if no.Kind == "done" {
				n++
			}
		}
		return n
	}
	runDetail := func(s *core.Session) string {
		t.Helper()
		runs, err := d.store.JobRuns(ctx, job.ID, 0)
		must(t, err)
		for _, r := range runs {
			if r.SessionID == s.ID {
				return r.Detail
			}
		}
		return ""
	}
	turn := func(s *core.Session) {
		hook(s, time.Second, "SessionStart", `{"source":"startup"}`)
		hook(s, time.Second, "UserPromptSubmit", `{"prompt":"go"}`)
		hook(s, 10*time.Minute, "PreToolUse", `{"tool_name":"Bash"}`)
	}

	// Done on its own: archived, without a notice, and its run says so.
	clean := runNow(t, d, job.ID)
	turn(clean)
	hook(clean, time.Second, "Stop", `{}`)
	if st := status(clean); st != core.StatusArchived {
		t.Errorf("a clean run: %s", st)
	}
	if n := doneNotices(); n != 0 {
		t.Errorf("an archived run notified: %d", n)
	}
	if got := runDetail(clean); !strings.Contains(got, core.ArchivedDetail) {
		t.Errorf("its run says %q", got)
	}

	// It asked you something: it stays, even once it's done.
	asked := runNow(t, d, job.ID)
	turn(asked)
	hook(asked, time.Second, "PermissionRequest", `{"tool_name":"Bash"}`)
	hook(asked, time.Second, "PostToolUse", `{"tool_name":"Bash"}`)
	hook(asked, time.Second, "Stop", `{}`)
	if st := status(asked); st != core.StatusDone {
		t.Errorf("a run that asked: %s", st)
	}

	// An error stays, and so does what comes after it.
	failed := runNow(t, d, job.ID)
	turn(failed)
	hook(failed, time.Second, "StopFailure", `{"error":"overloaded"}`)
	hook(failed, time.Second, "UserPromptSubmit", `{"prompt":"again"}`)
	hook(failed, time.Second, "Stop", `{}`)
	if st := status(failed); st != core.StatusDone {
		t.Errorf("a run that failed: %s", st)
	}

	// Background work still running: it waits for the work.
	bg := runNow(t, d, job.ID)
	turn(bg)
	hook(bg, time.Second, "PostToolUse", `{"tool_name":"Bash","tool_response":{"backgroundTaskId":"b1","stdout":""}}`)
	hook(bg, time.Second, "Stop", `{}`)
	if st := status(bg); st != core.StatusDone {
		t.Errorf("with background work: %s", st)
	}
	hook(bg, time.Minute, "UserPromptSubmit", `{"prompt":"`+wakeupPrompt("b1")+`"}`)
	hook(bg, time.Second, "Stop", `{}`)
	if st := status(bg); st != core.StatusArchived {
		t.Errorf("after its background work: %s", st)
	}

	// Without auto-archive, a run stays and notifies.
	job.AutoArchive = false
	job = mustSave(t, d, *job)
	kept := runNow(t, d, job.ID)
	turn(kept)
	before := doneNotices()
	hook(kept, time.Second, "Stop", `{}`)
	if st := status(kept); st != core.StatusDone || doneNotices() != before+1 {
		t.Errorf("without auto-archive: %s, %d notices", st, doneNotices()-before)
	}

	// A session that isn't a run is never archived.
	mine := &core.Session{Kind: core.KindHosted, HarnessKind: core.HarnessClaude, ClaudeSessionID: newUUID()}
	must(t, d.store.CreateSession(ctx, mine))
	turn(mine)
	hook(mine, time.Second, "Stop", `{}`)
	if st := status(mine); st != core.StatusDone {
		t.Errorf("not a run: %s", st)
	}
}
