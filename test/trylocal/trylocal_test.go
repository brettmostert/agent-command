//go:build darwin

// Package trylocal tests scripts/try-local.sh, which swaps this checkout's
// acmd in for Homebrew's and back, against a fake Homebrew folder and fake
// launchctl, osascript, open and brew.
package trylocal

import (
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
)

// fakeAcmd is an acmd that says which it is and logs its other commands.
// With FAKE_WOBBLE=1 its version also names the file it runs from.
func fakeAcmd(which string) string {
	return `#!/bin/sh
if [ "$1" = version ]; then
	if [ "${FAKE_WOBBLE:-}" = 1 ]; then echo "agent-command 0.121.0 (` + which + ` $0)"; else echo "agent-command 0.121.0 (` + which + `)"; fi
	exit 0
fi
echo "acmd $*" >>"$TRY_LOG"
`
}

// logger logs its name and arguments, and fails when FAIL_<name>=1.
const logger = `#!/bin/sh
name=$(basename "$0")
echo "$name $*" >>"$TRY_LOG"
eval "fail=\${FAIL_$name:-}"
[ "$fail" = 1 ] && exit 1
exit 0
`

type sandbox struct {
	t                                             *testing.T
	home, prefix, cellarBin, dist, app, log, path string
}

func newSandbox(t *testing.T) *sandbox {
	t.Helper()
	dir := t.TempDir()
	s := &sandbox{t: t, home: filepath.Join(dir, "home"), prefix: filepath.Join(dir, "brew"),
		dist: filepath.Join(dir, "dist"), app: filepath.Join(dir, "Applications", "Agent Command.app"), log: filepath.Join(dir, "log")}
	s.cellarBin = filepath.Join(s.prefix, "Cellar", "acmd", "0.121.0", "bin")
	fakebin := filepath.Join(dir, "fakebin")
	for _, d := range []string{s.home, s.cellarBin, filepath.Join(s.prefix, "bin"), filepath.Join(s.dist, "Agent Command.app"), s.app, fakebin} {
		must(t, os.MkdirAll(d, 0o755))
	}
	// As Homebrew's formula installs it: two copies, and the link runs acmd.
	s.write(filepath.Join(s.cellarBin, "acmd"), fakeAcmd("brew"))
	s.write(filepath.Join(s.cellarBin, "agent-command"), fakeAcmd("brew"))
	must(t, os.Symlink("../Cellar/acmd/0.121.0/bin/acmd", filepath.Join(s.prefix, "bin", "acmd")))
	s.write(filepath.Join(s.dist, "agent-command"), fakeAcmd("dev"))
	for _, name := range []string{"launchctl", "osascript", "open", "pgrep"} {
		s.write(filepath.Join(fakebin, name), logger)
	}
	// brew reinstall acmd puts Homebrew's acmd back.
	s.write(filepath.Join(fakebin, "brew"), `#!/bin/sh
echo "brew $*" >>"$TRY_LOG"
if [ "$1 $2" = "reinstall acmd" ]; then
	for n in acmd agent-command; do rm -f "$TRY_CELLAR_BIN/$n"; cp "$TRY_BREW_COPY" "$TRY_CELLAR_BIN/$n"; done
fi
exit 0
`)
	brewCopy := filepath.Join(dir, "brew-copy")
	s.write(brewCopy, fakeAcmd("brew"))
	s.path = fakebin + ":/usr/bin:/bin:/usr/sbin:/sbin"
	t.Setenv("TRY_BREW_COPY", brewCopy)
	t.Setenv("TRY_CELLAR_BIN", s.cellarBin)
	return s
}

func (s *sandbox) write(path, content string) {
	s.t.Helper()
	must(s.t, os.WriteFile(path, []byte(content), 0o755))
}

func (s *sandbox) run(env []string, args ...string) (string, error) {
	s.t.Helper()
	cmd := exec.Command("../../scripts/try-local.sh", args...)
	cmd.Env = append([]string{
		"HOME=" + s.home, "PATH=" + s.path, "TRY_LOG=" + s.log, "FAIL_pgrep=1", // the app has quit
		"TRY_BREW_COPY=" + os.Getenv("TRY_BREW_COPY"), "TRY_CELLAR_BIN=" + s.cellarBin,
		"ACMD_TRY_BREW_PREFIX=" + s.prefix, "ACMD_TRY_APP=" + s.app, "ACMD_TRY_DIST=" + s.dist,
	}, env...)
	out, err := cmd.CombinedOutput()
	return string(out), err
}

func (s *sandbox) mustRun(env []string, args ...string) string {
	s.t.Helper()
	out, err := s.run(env, args...)
	if err != nil {
		s.t.Fatalf("try-local.sh %v: %v\n%s", args, err, out)
	}
	return out
}

// inPlace is which acmd Homebrew's link runs now, and every copy of it
// beside the one it runs: "brew" or "dev", or "mixed".
func (s *sandbox) inPlace() string {
	s.t.Helper()
	out, err := exec.Command(filepath.Join(s.prefix, "bin", "acmd"), "version").Output()
	must(s.t, err)
	runs := "brew"
	if strings.Contains(string(out), "(dev") {
		runs = "dev"
	}
	for _, n := range []string{"acmd", "agent-command"} {
		b, err := os.ReadFile(filepath.Join(s.cellarBin, n))
		must(s.t, err)
		if strings.Contains(string(b), "(dev") != (runs == "dev") {
			return "mixed"
		}
	}
	return runs
}

func (s *sandbox) logged() string {
	b, _ := os.ReadFile(s.log)
	_ = os.Remove(s.log)
	return string(b)
}

func must(t *testing.T, err error) {
	t.Helper()
	if err != nil {
		t.Fatal(err)
	}
}

const service = "com.brettmostert.agent-command.daemon"

// on swaps the build in, keeping Homebrew's acmd, restarts the daemon and
// opens the new app; off puts it all back.
func TestOnAndOff(t *testing.T) {
	s := newSandbox(t)
	uid := strconv.Itoa(os.Getuid())
	if out := s.mustRun(nil, "status"); !strings.Contains(out, "off: agent-command 0.121.0 (brew)") {
		t.Errorf("status before: %s", out)
	}

	out := s.mustRun(nil, "on", "--no-build")
	if s.inPlace() != "dev" || !strings.Contains(out, "acmd is now agent-command 0.121.0 (dev)") {
		t.Fatalf("not swapped in:\n%s", out)
	}
	log := s.logged()
	for _, want := range []string{"launchctl kickstart -k gui/" + uid + "/" + service, "osascript", "open " + filepath.Join(s.dist, "Agent Command.app")} {
		if !strings.Contains(log, want) {
			t.Errorf("on didn't run %q:\n%s", want, log)
		}
	}
	if out := s.mustRun(nil, "status"); !strings.Contains(out, "on: agent-command 0.121.0 (dev) (Homebrew's 0.121.0 is kept)") {
		t.Errorf("status on: %s", out)
	}

	// A second on keeps Homebrew's copy, not the build.
	s.mustRun(nil, "on", "--no-build")
	s.logged()

	out = s.mustRun(nil, "off")
	if s.inPlace() != "brew" || !strings.Contains(out, "acmd is now agent-command 0.121.0 (brew)") {
		t.Fatalf("not put back:\n%s", out)
	}
	log = s.logged()
	if !strings.Contains(log, "launchctl kickstart -k") || !strings.Contains(log, "open "+s.app) || strings.Contains(log, "brew reinstall") {
		t.Errorf("off ran:\n%s", log)
	}
	if _, err := os.Stat(filepath.Join(s.home, "Library", "Application Support", "acmd-try-local")); !os.IsNotExist(err) {
		t.Errorf("the copy is still kept: %v", err)
	}
}

// With no copy kept, off reinstalls Homebrew's acmd.
func TestOffWithNoCopyReinstalls(t *testing.T) {
	s := newSandbox(t)
	s.write(filepath.Join(s.cellarBin, "acmd"), fakeAcmd("dev"))
	s.write(filepath.Join(s.cellarBin, "agent-command"), fakeAcmd("dev"))
	s.mustRun(nil, "off")
	if s.inPlace() != "brew" || !strings.Contains(s.logged(), "brew reinstall acmd") {
		t.Error("didn't reinstall")
	}
}

// Without the service, the daemon is stopped, and the next client starts it.
func TestWithoutTheServiceTheDaemonStops(t *testing.T) {
	s := newSandbox(t)
	out := s.mustRun([]string{"FAIL_launchctl=1"}, "on", "--no-build")
	if !strings.Contains(s.logged(), "acmd daemon stop") || !strings.Contains(out, "stopped the daemon") {
		t.Errorf("didn't stop the daemon:\n%s", out)
	}
}

// on --no-build with nothing built changes nothing.
func TestOnWithNoBuildFails(t *testing.T) {
	s := newSandbox(t)
	must(t, os.Remove(filepath.Join(s.dist, "agent-command")))
	out, err := s.run(nil, "on", "--no-build")
	if err == nil || !strings.Contains(out, "no build at") || s.inPlace() != "brew" {
		t.Errorf("on with no build: %v\n%s", err, out)
	}
	if strings.Contains(s.logged(), "launchctl") {
		t.Error("it restarted the daemon")
	}
}

// After a brew upgrade, Homebrew's acmd is in place again: off forgets the old
// copy, and doesn't put it in the new version's folder.
func TestAnUpgradeForgetsTheCopy(t *testing.T) {
	s := newSandbox(t)
	s.mustRun(nil, "on", "--no-build")
	upgraded := filepath.Join(s.prefix, "Cellar", "acmd", "0.122.0", "bin")
	must(t, os.MkdirAll(upgraded, 0o755))
	s.write(filepath.Join(upgraded, "agent-command"), fakeAcmd("brew 0.122.0"))
	s.write(filepath.Join(upgraded, "acmd"), fakeAcmd("brew 0.122.0"))
	link := filepath.Join(s.prefix, "bin", "acmd")
	must(t, os.Remove(link))
	must(t, os.Symlink("../Cellar/acmd/0.122.0/bin/acmd", link))

	out := s.mustRun(nil, "off")
	b, err := os.ReadFile(filepath.Join(upgraded, "agent-command"))
	must(t, err)
	if !strings.Contains(string(b), "brew 0.122.0") || !strings.Contains(out, "Homebrew has upgraded acmd") || strings.Contains(s.logged(), "brew reinstall") {
		t.Errorf("off after an upgrade:\n%s", out)
	}
}

// Where acmd is a link to agent-command, the one file is swapped.
func TestALinkedCopyIsSwappedThroughItsTarget(t *testing.T) {
	s := newSandbox(t)
	must(t, os.Remove(filepath.Join(s.cellarBin, "acmd")))
	must(t, os.Symlink("agent-command", filepath.Join(s.cellarBin, "acmd")))
	s.mustRun(nil, "on", "--no-build")
	if s.inPlace() != "dev" {
		t.Fatal("not swapped in")
	}
	s.mustRun(nil, "off")
	if s.inPlace() != "brew" {
		t.Error("not put back")
	}
}

// If the link doesn't run the build after the swap, Homebrew's acmd goes
// back, and the daemon and app are left alone.
func TestASwapThatDoesntTakeIsPutBack(t *testing.T) {
	s := newSandbox(t)
	out, err := s.run([]string{"FAKE_WOBBLE=1"}, "on", "--no-build")
	if err == nil || !strings.Contains(out, "not the build") || s.inPlace() != "brew" {
		t.Errorf("a swap that didn't take: %v\n%s", err, out)
	}
	if log := s.logged(); strings.Contains(log, "launchctl") || strings.Contains(log, "open ") {
		t.Errorf("it went on to restart and open:\n%s", log)
	}
	if _, err := os.Stat(filepath.Join(s.home, "Library", "Application Support", "acmd-try-local")); !os.IsNotExist(err) {
		t.Errorf("the copy is still kept: %v", err)
	}
}
