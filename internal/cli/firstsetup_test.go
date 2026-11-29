package cli

import (
	"context"
	"os"
	"os/user"
	"runtime"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/service"
	"github.com/brettmostert/agent-command/internal/setup"
)

// realForeignHome is foreignHome as acmd has it: TestMain swaps it out, since
// the tests' sandbox stands in for your home.
var realForeignHome = foreignHome

// homeVar is the variable os.UserHomeDir reads.
func homeVar() string {
	if runtime.GOOS == "windows" {
		return "USERPROFILE"
	}
	return "HOME"
}

func TestForeignHomeIsAHomeThatIsntYours(t *testing.T) {
	u, err := user.Current()
	if err != nil || u.HomeDir == "" {
		t.Skip("no home folder for this user")
	}
	t.Setenv(homeVar(), u.HomeDir)
	if why := realForeignHome(); why != "" {
		t.Errorf("your own home is foreign: %s", why)
	}
	throwaway := t.TempDir() // as Homebrew's sandbox sets it
	t.Setenv(homeVar(), throwaway)
	if why := realForeignHome(); !strings.Contains(why, throwaway) || !strings.Contains(why, u.HomeDir) {
		t.Errorf("a throwaway home: %q", why)
	}
}

// Homebrew runs its install steps with HOME set to a throwaway folder. There
// the service manager's service is still yours: init must leave it alone.
func TestInitFromAForeignHomeLeavesTheServiceAlone(t *testing.T) {
	sessionsHere(t)
	newSandbox(t)
	t.Setenv("ACMD_NO_AUTO_INIT", "1")
	f := withService(t, "darwin")
	if _, err := f.Env().Install(context.Background(), "/opt/homebrew/bin/acmd", service.InstallOptions{}); err != nil {
		t.Fatal(err)
	}
	orig := foreignHome
	foreignHome = func() string { return "HOME is /tmp/brew-home, not your home folder (/Users/you)" }
	t.Cleanup(func() { foreignHome = orig })
	before := len(f.Calls())

	out, _, err := execute(t, "", "init", "--dry-run")
	if err != nil || !strings.Contains(out, "skip      the service: HOME is /tmp/brew-home") {
		t.Errorf("dry run: %v\n%s", err, out)
	}
	out, _, err = execute(t, "", "init")
	if err != nil || !strings.Contains(out, "The service was left alone: HOME is /tmp/brew-home") {
		t.Errorf("init: %v\n%s", err, out)
	}
	if _, err := run(t, "acmd", "service", "install"); err == nil || !strings.Contains(err.Error(), "HOME is /tmp/brew-home") {
		t.Errorf("service install: %v", err)
	}
	if calls := f.Calls()[before:]; len(calls) != 0 {
		t.Errorf("a foreign home reached the service: %q", calls)
	}
	if !f.Running() {
		t.Error("the service stopped")
	}
}

// The first acmd command sets acmd up by itself, without asking, and says so
// on stderr; the command's own output stays as it is.
func TestFirstUseSetsAcmdUpWithoutAsking(t *testing.T) {
	sessionsHere(t)
	s := newSandbox(t)
	_, errOut, _ := execute(t, "", "list") // no daemon in tests: only setup matters
	if !strings.Contains(errOut, "setting itself up") || strings.Contains(errOut, "[Y/n]") {
		t.Errorf("first use said:\n%s", errOut)
	}
	if _, ok, _ := setup.ReadRecord(s.paths.Setup()); !ok {
		t.Error("first use didn't set acmd up")
	}
	if b, _ := os.ReadFile(s.settings); !strings.Contains(string(b), "hook") {
		t.Errorf("no hooks after first use: %s", b)
	}
	_, errOut, _ = execute(t, "", "list")
	if strings.Contains(errOut, "setting itself up") {
		t.Errorf("set up again:\n%s", errOut)
	}
}

func TestFirstUseLeavesSetupAloneWhenItIsntItsToDo(t *testing.T) {
	sessionsHere(t)
	for name, prep := range map[string]func(t *testing.T){
		"turned off": func(t *testing.T) { t.Setenv("ACMD_NO_AUTO_INIT", "1") },
		"foreign home": func(t *testing.T) {
			orig := foreignHome
			foreignHome = func() string { return "HOME is elsewhere" }
			t.Cleanup(func() { foreignHome = orig })
		},
		"other folders": func(t *testing.T) {
			orig := onDefaultFolders
			onDefaultFolders = func() bool { return false }
			t.Cleanup(func() { onDefaultFolders = orig })
		},
	} {
		t.Run(name, func(t *testing.T) {
			s := newSandbox(t)
			prep(t)
			_, errOut, _ := execute(t, "", "list")
			if strings.Contains(errOut, "setting itself up") {
				t.Errorf("set up:\n%s", errOut)
			}
			if _, ok, _ := setup.ReadRecord(s.paths.Setup()); ok {
				t.Error("wrote a setup record")
			}
			if needsFirstSetup(s.paths) {
				t.Error("the daemon would set up")
			}
		})
	}
}
