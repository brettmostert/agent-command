package cli

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/remote/api"
)

func TestTakeOverSendsTheSessionsAndHarness(t *testing.T) {
	f := newFakeDaemon(t)
	f.reply(ipc.OpSnapshot, ipc.Snapshot{Harnesses: fanOutHarnesses, Sessions: ipc.SessionsOf([]*core.Session{
		{ID: "01OLD", Name: "fix login", HarnessKind: core.HarnessClaude},
		{ID: "01MINE", Name: "agy here", HarnessKind: core.HarnessAntigravity},
		{ID: "r1", Name: "on studio", Host: "studio", HarnessKind: core.HarnessClaude},
	})})
	f.reply(ipc.OpRemoteHarnesses, api.Harnesses{Harnesses: []api.Harness{{ID: "hw", Name: "Studio Work", Kind: core.HarnessClaude}}})
	var got []ipc.TakeOverRequest
	f.handle(ipc.OpSessionTakeOver, func(raw json.RawMessage) (any, error) {
		var r ipc.TakeOverRequest
		must(t, json.Unmarshal(raw, &r))
		got = append(got, r)
		return ipc.SessionOf(&core.Session{ID: "01NEW", Name: "fix login - 2"}), nil
	})

	out := mustRun(t, "takeover", "01OLD", "--harness", "Work")
	if !strings.Contains(out, `Started "fix login - 2" to take over from "fix login" (01NEW).`) {
		t.Errorf("printed %s", out)
	}
	mustRun(t, "takeover", "01OLD", "--harness", "agy")
	mustRun(t, "takeover", "01OLD", "--into", "01MINE")
	mustRun(t, "takeover", "r1", "--harness", "studio_work")
	want := []ipc.TakeOverRequest{
		{From: "01OLD", HarnessID: "01WORK", HarnessKind: core.HarnessClaude},
		{From: "01OLD", HarnessKind: core.HarnessAntigravity},
		{From: "01OLD", Into: "01MINE"},
		{Host: "studio", From: "r1", HarnessID: "hw", HarnessKind: core.HarnessClaude},
	}
	if len(got) != len(want) {
		t.Fatalf("sent %+v", got)
	}
	for i := range want {
		if got[i] != want[i] {
			t.Errorf("request %d: %+v, want %+v", i, got[i], want[i])
		}
	}

	if _, err := acmd(t, "takeover", "01OLD", "--into", "r1"); err == nil || !strings.Contains(err.Error(), "different machines") {
		t.Errorf("across machines: %v", err)
	}
	if _, err := acmd(t, "takeover", "01OLD", "--into", "01MINE", "--harness", "claude"); err == nil || !strings.Contains(err.Error(), "not both") {
		t.Errorf("both: %v", err)
	}
	if len(got) != len(want) {
		t.Errorf("a refused take-over was sent: %+v", got[len(want):])
	}
}
