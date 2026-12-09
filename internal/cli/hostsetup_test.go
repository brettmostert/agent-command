package cli

import (
	"bytes"
	"errors"
	"runtime"
	"slices"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/daemon"
)

// A setup command that works runs, then the agent starts in its place.
func TestSetupThenTheAgent(t *testing.T) {
	setupHere(t)
	var out bytes.Buffer
	var started []string
	err := runSetup(strings.NewReader(""), &out, "echo installing", []string{"claude", "--model", "opus"},
		func(string) { t.Error("reported a failure") }, func(argv []string) error { started = argv; return nil })
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Equal(started, []string{"claude", "--model", "opus"}) {
		t.Errorf("started %q", started)
	}
	if !strings.Contains(out.String(), "running the setup command: echo installing") || !strings.Contains(out.String(), "installing\n") {
		t.Errorf("the session showed:\n%s", out.String())
	}
}

// A setup command that fails stops the agent, says why, and waits for Enter.
func TestSetupThatFailsStopsTheAgent(t *testing.T) {
	setupHere(t)
	var out bytes.Buffer
	var reported string
	err := runSetup(strings.NewReader("\n"), &out, "echo broken >&2; exit 3", []string{"claude"},
		func(msg string) { reported = msg }, func([]string) error { t.Error("the agent started"); return nil })
	if !errors.Is(err, errSetupFailed) {
		t.Fatalf("err = %v", err)
	}
	if !strings.Contains(reported, "exit status 3") || !strings.Contains(reported, "didn't start") {
		t.Errorf("reported %q", reported)
	}
	for _, want := range []string{"broken", "exit status 3", "Press Enter"} {
		if !strings.Contains(out.String(), want) {
			t.Errorf("the session lacks %q:\n%s", want, out.String())
		}
	}
}

// The host runs setup through acmd itself, with the harness after it.
func TestHostServeArgsCarrySetup(t *testing.T) {
	got := hostServeArgs(daemon.HostRequest{ID: "s1", Kind: core.HarnessClaude, Dir: "/w", Setup: "npm ci"})
	if i := slices.Index(got, "--setup"); i < 0 || got[i+1] != "npm ci" {
		t.Errorf("args %q", got)
	}
	argv := setupArgv("/bin/acmd", "s1", "npm ci", []string{"claude", "--model", "opus"})
	want := []string{"/bin/acmd", "host", "setup", "--session", "s1", "--run", "npm ci", "--", "claude", "--model", "opus"}
	if !slices.Equal(argv, want) {
		t.Errorf("argv %q", argv)
	}
}

// setupHere skips a test that runs a setup command: Windows is client-only,
// so it runs no sessions and no setup commands.
func setupHere(t *testing.T) {
	t.Helper()
	if runtime.GOOS == "windows" {
		t.Skip("runs a setup command with /bin/sh; Windows is client-only")
	}
}
