package cli

import (
	"encoding/json"
	"errors"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/releasenotes"
)

func TestReleaseNotesPrintsEveryVersionNewestFirst(t *testing.T) {
	out, err := run(t, "acmd", "release-notes")
	if err != nil {
		t.Fatal(err)
	}
	all, _ := releasenotes.All()
	if !strings.HasPrefix(out, all[0].Version+" (") || !strings.Contains(out, "\n0.1.0 (2026-10-30)\n") {
		t.Errorf("release-notes should run newest to oldest:\n%.300s", out)
	}
	// 0.100.0 broke the conversations op: it says what to expect, with its PR.
	if !strings.Contains(out, "0.100.0 (2026-11-28)\n  Breaking: what to expect\n    - The `conversations` op") ||
		!strings.Contains(out, releasenotes.Repo+"/pull/224") {
		t.Error("0.100.0's breaking note is missing")
	}
}

func TestReleaseNotesSince(t *testing.T) {
	out, err := run(t, "acmd", "release-notes", "--since", "0.99.0")
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(out, "0.100.0 (") || strings.Contains(out, "0.99.0 (") {
		t.Errorf("--since 0.99.0 should start after 0.99.0:\n%s", out)
	}
	all, _ := releasenotes.All()
	out, err = run(t, "acmd", "release-notes", "--since", all[0].Version)
	if err != nil || out != "No release after "+all[0].Version+".\n" {
		t.Errorf("after the newest = %q, %v", out, err)
	}
	_, err = run(t, "acmd", "release-notes", "--since", "latest")
	if !errors.As(err, new(usageError)) {
		t.Errorf("--since latest = %v, want a usage error", err)
	}
}

func TestReleaseNotesJSON(t *testing.T) {
	out, err := run(t, "acmd", "release-notes", "--since", "0.99.0", "--json")
	if err != nil {
		t.Fatal(err)
	}
	var got []releasenotes.Release
	if err := json.Unmarshal([]byte(out), &got); err != nil {
		t.Fatalf("not JSON: %v\n%s", err, out)
	}
	last := got[len(got)-1]
	if last.Version != "0.100.0" || len(last.Breaking) != 1 || last.Breaking[0].PR != 224 {
		t.Errorf("0.100.0 = %+v", last)
	}
}
