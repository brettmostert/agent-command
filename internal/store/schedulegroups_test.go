package store

import (
	"errors"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/core"
)

// Coming from 0.104: each job gets a schedule group in its group (or that
// group's parent, as groups nest two levels), its live runs move in and out
// of any set, and jobs that continued or reused a session run in a new one.
func TestScheduleGroupsMigration(t *testing.T) {
	s, p := open(t)
	for _, q := range append(undoWorkspaces, []string{
		`DROP INDEX groups_job`, `DROP INDEX groups_live_name`, `ALTER TABLE groups DROP COLUMN job_id`,
		`CREATE UNIQUE INDEX groups_live_name ON groups (lower(name)) WHERE archived_at = 0`,
		`INSERT INTO groups (id, name, color, sort_key, created_at) VALUES ('top', 'Top', 'green', 10, 1), ('kid', 'Kid', 'red', 20, 1)`,
		`UPDATE groups SET parent_id = 'top' WHERE id = 'kid'`,
		`INSERT INTO jobs (id, spec, cron, once_at, paused, created_at, updated_at, last_due) VALUES
			('j1', '{"name":"Nightly","group_id":"kid","where":"session","session_id":"s9","cwd":"/w","reuse":true,"prompt":"p"}', '0 2 * * *', 0, 0, 1, 1, 1),
			('j2', '{"name":"Top","where":"folder","cwd":"/w","prompt":"p"}', '0 3 * * *', 0, 0, 1, 1, 1)`,
		`INSERT INTO sets (id, created_at) VALUES ('set1', 1)`,
		`INSERT INTO sessions (id, group_id, status, job_id, set_id, set_order, created_at) VALUES
			('live', 'top', 'done', 'j1', 'set1', 1, 1), ('mine', 'top', 'done', '', 'set1', 2, 1),
			('old', 'top', 'archived', 'j1', '', 0, 1), ('far', NULL, 'done', 'j1', '', 0, 1)`,
		`UPDATE sessions SET host = 'studio', remote_id = 'r1' WHERE id = 'far'`,
		`PRAGMA user_version = 27`,
	}...) {
		if _, err := s.db.Exec(q); err != nil {
			t.Fatal(q, err)
		}
	}
	must(t, s.Close())
	s2, err := Open(ctx, p)
	must(t, err)
	defer s2.Close()

	j1, err := s2.Job(ctx, "j1")
	must(t, err)
	if j1.Where != core.WhereFolder || j1.Cwd != "/w" || j1.GroupID != "top" {
		t.Errorf("j1 = %+v", j1.JobSpec)
	}
	var spec string
	must(t, s2.db.QueryRow(`SELECT spec FROM jobs WHERE id = 'j1'`).Scan(&spec))
	for _, gone := range []string{"reuse", "session_id", "group_id"} {
		if strings.Contains(spec, gone) {
			t.Errorf("the spec still has %s: %s", gone, spec)
		}
	}
	g, err := s2.JobGroup(ctx, "j1")
	must(t, err)
	if g.Name != "Nightly" || g.ParentID != "top" || g.Color != "green" || !g.IsSchedule() {
		t.Errorf("j1's group = %+v", g)
	}
	if g2, err := s2.JobGroup(ctx, "j2"); err != nil || g2.ParentID != "" || g2.Name != "Top" {
		t.Errorf("j2's group = %+v %v", g2, err)
	}
	for id, want := range map[string]string{"live": g.ID, "old": "top", "mine": "top", "far": ""} {
		sess, err := s2.Session(ctx, id)
		must(t, err)
		if sess.GroupID != want || sess.SetID != "" {
			t.Errorf("%s: group %q set %q, want group %q", id, sess.GroupID, sess.SetID, want)
		}
	}
	if _, err := s2.Set(ctx, "set1"); !errors.Is(err, ErrNotFound) {
		t.Errorf("the set of one is still there: %v", err)
	}
}

func TestScheduleGroupStore(t *testing.T) {
	s, _ := open(t)
	plain, err := s.CreateGroup(ctx, "", "Nightly", "")
	must(t, err)
	g, err := s.CreateScheduleGroup(ctx, "j1", "Nightly", "", "", plain.ID)
	must(t, err)
	if g.ParentID != plain.ID || g.Color == "" || !g.IsSchedule() || g.KindMark() != "◷" {
		t.Errorf("made %+v", g)
	}
	if _, err := s.CreateScheduleGroup(ctx, "j1", " ", "", "", ""); !errors.Is(err, ErrEmptyName) {
		t.Errorf("no name: %v", err)
	}
	if got, err := s.JobGroup(ctx, "j1"); err != nil || got.ID != g.ID {
		t.Errorf("found %+v %v", got, err)
	}
	if _, err := s.JobGroup(ctx, ""); !errors.Is(err, ErrNotFound) {
		t.Errorf("no job: %v", err)
	}
	must(t, s.SetGroupArchived(ctx, g.ID, true)) // a deleted job's group is archived first
	must(t, s.ReleaseJobGroup(ctx, "j1"))
	if after, _ := s.Group(ctx, g.ID); after.IsSchedule() {
		t.Errorf("released %+v", after)
	}

	// A run's detail says it was archived, on its latest started run only.
	job := &core.Job{JobSpec: core.JobSpec{Name: "n", Where: core.WhereFolder, Cwd: "/w"}, Cron: "0 * * * *"}
	must(t, s.SaveJob(ctx, job))
	must(t, s.RecordRun(ctx, &core.JobRun{JobID: job.ID, Result: core.RunStarted, SessionID: "s1"}))
	must(t, s.RecordRun(ctx, &core.JobRun{JobID: job.ID, Result: core.RunSkipped, SessionID: "s1", Detail: "The last run was still going."}))
	must(t, s.NoteRunArchived(ctx, "s1"))
	runs, err := s.JobRuns(ctx, job.ID, 0)
	must(t, err)
	if runs[0].Detail != "The last run was still going." || runs[1].Detail != core.ArchivedDetail {
		t.Errorf("runs %+v", runs)
	}

	// What a session stopped for you for.
	for _, e := range []LoggedEvent{{SessionID: "a", Kind: "Stop", Detail: "done"}, {SessionID: "b", Kind: "antigravity:state", Detail: "waiting blocked x"},
		{SessionID: "c", Kind: string(core.EventInterrupted), Detail: "done"}, {SessionID: "d", Kind: "StopFailure", Detail: "error"}} {
		must(t, s.AppendEvent(ctx, e))
	}
	for id, want := range map[string]bool{"a": false, "b": true, "c": true, "d": true, "none": false} {
		if got, err := s.NeededYou(ctx, id); err != nil || got != want {
			t.Errorf("%s needed you: %v %v", id, got, err)
		}
	}
}
