package daemon

import (
	"bytes"
	"context"
	"log"
	"path/filepath"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/core"
)

// What's been archived longer than archive.clear_after is cleared: sessions,
// and archived groups left with nothing in them. Live sessions, newer ones,
// a host's and groups still in use stay. "0" keeps everything.
func TestClearingTheArchive(t *testing.T) {
	d, clock, _ := notifyDaemon(t, config.Default().Notify)
	ctx := context.Background()
	var logged bytes.Buffer
	d.cfg.Log = log.New(&logged, "", 0)
	d.cfg.ConfigFile = filepath.Join(t.TempDir(), "config.toml")
	*clock = time.Now()
	st := d.store

	group := func(name, parent string, archived bool) string {
		t.Helper()
		g, err := st.CreateGroup(ctx, "", name, "")
		must(t, err)
		if parent != "" {
			must(t, st.SetGroupParent(ctx, g.ID, parent, 0))
		}
		if archived {
			must(t, st.SetGroupArchived(ctx, g.ID, true))
		}
		return g.ID
	}
	session := func(id, groupID, host string, archivedAgo time.Duration) {
		t.Helper()
		s := &core.Session{ID: id, GroupID: groupID, Host: host, Cwd: "/w", Status: core.StatusPaused}
		if archivedAgo > 0 {
			s.Status, s.ArchivedAt = core.StatusArchived, clock.Add(-archivedAgo)
		}
		must(t, st.CreateSession(ctx, s))
	}
	old := 15 * 24 * time.Hour
	outer := group("outer", "", true)
	inner := group("inner", outer, true)
	kept := group("kept", "", true)
	live := group("live", "", false)
	session("old", inner, "", old)
	session("new", kept, "", time.Hour)
	session("running", live, "", 0)
	session("hosted", "", "mini", old)

	// Groups archived just now are too new.
	if s, g := d.clearArchive(ctx); s != 1 || g != 2 {
		t.Errorf("cleared %d sessions and %d groups; want 1 and 2 (an empty group goes with its last session)", s, g)
	}
	exists := func(id string) bool {
		_, err := st.Session(ctx, id)
		return err == nil
	}
	if exists("old") || !exists("new") || !exists("running") || !exists("hosted") {
		t.Error("the wrong sessions were cleared")
	}
	for id, want := range map[string]bool{outer: false, inner: false, kept: true, live: true} {
		if _, err := st.Group(ctx, id); (err == nil) != want {
			t.Errorf("group %s kept = %v, want %v", id, err == nil, want)
		}
	}
	if logged.Len() == 0 {
		t.Error("clearing wasn't logged")
	}

	// An empty archived group goes once it's old enough; "0" keeps it.
	empty := group("empty", "", true)
	*clock = clock.Add(old)
	_, err := d.settings().Set(map[string]any{"archive.clear_after": "0"})
	must(t, err)
	if s, g := d.clearArchive(ctx); s+g != 0 {
		t.Errorf("0 cleared %d sessions and %d groups", s, g)
	}
	_, err = d.settings().Set(map[string]any{"archive.clear_after": "336h"})
	must(t, err)
	if s, g := d.clearArchive(ctx); s != 1 || g != 2 {
		t.Errorf("cleared %d sessions and %d groups; want 1 (new) and 2 (kept, empty)", s, g)
	}
	if _, err := st.Group(ctx, empty); err == nil {
		t.Error("the empty group stayed")
	}
	if _, err := st.Group(ctx, live); err != nil {
		t.Error("a group in use was deleted")
	}
}

// Purging the last session in an archived group deletes the group, however
// new; a live group stays.
func TestPurgeTakesAnEmptiedArchivedGroup(t *testing.T) {
	d, _, _ := notifyDaemon(t, config.Default().Notify)
	ctx := context.Background()
	st := d.store
	archived, err := st.CreateGroup(ctx, "", "done", "")
	must(t, err)
	must(t, st.SetGroupArchived(ctx, archived.ID, true))
	live, err := st.CreateGroup(ctx, "", "live", "")
	must(t, err)
	for id, g := range map[string]string{"a1": archived.ID, "a2": archived.ID, "l1": live.ID} {
		must(t, st.CreateSession(ctx, &core.Session{ID: id, GroupID: g, Cwd: "/w", Status: core.StatusArchived, ArchivedAt: time.Now()}))
	}
	gone := func(id string) bool {
		_, err := st.Group(ctx, id)
		return err != nil
	}
	must(t, purged(d.purge(ctx, "a1")))
	if gone(archived.ID) {
		t.Error("the group went with a session still in it")
	}
	must(t, purged(d.purge(ctx, "a2")))
	must(t, purged(d.purge(ctx, "l1")))
	if !gone(archived.ID) || gone(live.ID) {
		t.Errorf("archived gone = %v, live gone = %v", gone(archived.ID), gone(live.ID))
	}
}

// purged is purge's error, its note dropped.
func purged(_ string, err error) error { return err }
