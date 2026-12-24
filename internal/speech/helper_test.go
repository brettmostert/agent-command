package speech

import (
	"bytes"
	"context"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"syscall"
	"testing"
	"time"
)

// fakeHelper writes an executable script that records its arguments.
func fakeHelper(t *testing.T, dir, body string) string {
	t.Helper()
	p := filepath.Join(dir, helperFileName())
	if runtime.GOOS == "windows" {
		if err := os.WriteFile(p, []byte("@echo off\r\n"+body+"\r\n"), 0o700); err != nil {
			t.Fatal(err)
		}
		return p
	}
	if err := os.WriteFile(p, []byte("#!/bin/sh\n"+body+"\n"), 0o700); err != nil {
		t.Fatal(err)
	}
	return p
}

func TestFindHelper(t *testing.T) {
	dir := t.TempDir()
	orig := executable
	t.Cleanup(func() { executable = orig })
	t.Setenv("PATH", t.TempDir())
	t.Setenv("ACMD_SPEECH_HELPER", "")

	// next to acmd (dev build, release archive)
	bin := filepath.Join(dir, "bin")
	_ = os.MkdirAll(bin, 0o700)
	executable = func() (string, error) { return filepath.Join(bin, "agent-command"), nil }
	if _, err := FindHelper(); err == nil {
		t.Error("found a helper that isn't there")
	}
	// Homebrew: ../libexec
	libexec := filepath.Join(dir, "libexec")
	_ = os.MkdirAll(libexec, 0o700)
	want := fakeHelper(t, libexec, "")
	if got, err := FindHelper(); err != nil || got != want {
		t.Errorf("libexec: %q %v", got, err)
	}
	want = fakeHelper(t, bin, "")
	if got, err := FindHelper(); err != nil || got != want {
		t.Errorf("next to acmd: %q %v", got, err)
	}
	// through a symlink (brew's bin/acmd -> Cellar)
	if runtime.GOOS != "windows" {
		link := filepath.Join(t.TempDir(), "acmd")
		_ = os.Symlink(filepath.Join(bin, "agent-command"), link)
		_ = os.WriteFile(filepath.Join(bin, "agent-command"), nil, 0o700)
		executable = func() (string, error) { return link, nil }
		if got, err := FindHelper(); err != nil || filepath.Base(got) != helperFileName() {
			t.Errorf("symlinked acmd: %q %v", got, err)
		}
	}
	// the environment wins, and must be executable
	t.Setenv("ACMD_SPEECH_HELPER", filepath.Join(dir, "nope"))
	if _, err := FindHelper(); err == nil || !strings.Contains(err.Error(), "ACMD_SPEECH_HELPER") {
		t.Errorf("bad env: %v", err)
	}
	t.Setenv("ACMD_SPEECH_HELPER", want)
	if got, _ := FindHelper(); got != want {
		t.Errorf("env: %q", got)
	}
}

func TestInstallAndStatus(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("uses POSIX shell script helper")
	}
	e := testEngine(t)
	e.Helper = ""
	t.Setenv("ACMD_SPEECH_HELPER", filepath.Join(t.TempDir(), "missing"))
	if !strings.Contains(e.Status(), "helper is missing") {
		t.Errorf("no helper: %q", e.Status())
	}
	args := filepath.Join(t.TempDir(), "args")
	e.Helper = fakeHelper(t, t.TempDir(), `echo "$@" > `+args)
	if e.Status() != "not installed" {
		t.Errorf("fresh: %q", e.Status())
	}
	var out bytes.Buffer
	if err := e.Install(context.Background(), &out); err != nil {
		t.Fatal(err)
	}
	b, _ := os.ReadFile(args)
	if got := strings.TrimSpace(string(b)); got != "--prefetch --dir "+filepath.Join(e.Dir, "onnx")+" --voice af_heart:0.6,af_bella:0.4" {
		t.Errorf("helper args %q", got)
	}
	if e.Status() != "" {
		t.Errorf("after install: %q, %s", e.Status(), out.String())
	}
	other := *e
	other.Voice = "af_sky"
	if !strings.Contains(other.Status(), "another voice") {
		t.Errorf("other voice: %q", other.Status())
	}
	if e.Socket() == other.Socket() {
		t.Error("the socket doesn't follow the voice")
	}
	// a failing helper reports its output
	e.Helper = fakeHelper(t, t.TempDir(), `echo "no network" >&2; exit 3`)
	if err := e.Install(context.Background(), &out); err == nil || !strings.Contains(err.Error(), "no network") {
		t.Errorf("failed install: %v", err)
	}
}

func must(t *testing.T, err error) {
	t.Helper()
	if err != nil {
		t.Fatal(err)
	}
}

// oldEngines lays out what previous engines (Python, Core ML, MLX)
// left in the speech folder.
func oldEngines(t *testing.T, e *Engine) []string {
	t.Helper()
	files := []string{"venv/bin/python", "engine.py", "engine.pid", "installed.json", "swift/engine.pid", "mlx/installed.json"}
	for _, f := range files {
		must(t, os.MkdirAll(filepath.Dir(filepath.Join(e.Dir, f)), 0o700))
		must(t, os.WriteFile(filepath.Join(e.Dir, f), []byte(`{"voice":"af_heart"}`), 0o600))
	}
	return files
}

// A speech folder with only old engines' files is not installed, and
// installing leaves those files alone.
func TestOldEnginesAreNotAnInstall(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("uses POSIX shell script helper")
	}
	e := testEngine(t)
	e.Helper = fakeHelper(t, t.TempDir(), `exit 0`)
	files := oldEngines(t, e)
	if e.Status() != "not installed" {
		t.Errorf("with old engines' files: %q", e.Status())
	}
	var out bytes.Buffer
	if err := e.Install(context.Background(), &out); err != nil {
		t.Fatal(err)
	}
	if e.Status() != "" {
		t.Errorf("after install: %q", e.Status())
	}
	for _, f := range files {
		if _, err := os.Stat(filepath.Join(e.Dir, f)); err != nil {
			t.Errorf("install removed %s", f)
		}
	}
	// uninstall removes the whole folder
	orig := processCommand
	t.Cleanup(func() { processCommand = orig })
	processCommand = func(int) string { return "" }
	must(t, e.Uninstall())
	if _, err := os.Stat(e.Dir); !os.IsNotExist(err) {
		t.Errorf("speech folder left: %v", err)
	}
}

func TestStopPIDOnlyStopsTheEngine(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("uses POSIX sleep and signal 0")
	}
	// a real process that isn't an engine: its pid is in the file, but
	// it must not be signaled
	c := exec.Command("sleep", "5")
	must(t, c.Start())
	t.Cleanup(func() { _ = c.Process.Kill(); _ = c.Wait() })
	f := filepath.Join(t.TempDir(), "engine.pid")
	must(t, os.WriteFile(f, []byte(fmt.Sprint(c.Process.Pid)), 0o600))
	stopPID(f, "engine.py")
	time.Sleep(50 * time.Millisecond)
	if c.ProcessState != nil || c.Process.Signal(syscall.Signal(0)) != nil {
		t.Fatal("a reused pid was stopped")
	}
	// it is the engine: stopped
	stopPID(f, "sleep")
	done := make(chan error, 1)
	go func() { done <- c.Wait() }()
	select {
	case err := <-done:
		_ = err // killed by SIGTERM
	case <-time.After(3 * time.Second):
		t.Fatal("the engine wasn't stopped")
	}
	stopPID(filepath.Join(t.TempDir(), "none"), "x") // no file: nothing happens
}

func TestServeCommand(t *testing.T) {
	e := testEngine(t)
	e.Helper = "/x/acmd-speech"
	c, err := e.serveCommand(90 * time.Second)
	if err != nil {
		t.Fatal(err)
	}
	want := []string{"/x/acmd-speech", "--serve", e.Socket(), "--dir", filepath.Join(e.Dir, "onnx"), "--voice", e.Voice, "--idle", "90"}
	if strings.Join(c.Args, " ") != strings.Join(want, " ") {
		t.Errorf("args %q", c.Args)
	}
}

func TestStartRunsHelper(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("uses POSIX shell script helper")
	}
	e := testEngine(t)
	e.Helper = fakeHelper(t, t.TempDir(), `echo "boom" >&2; exit 1`)
	must(t, os.MkdirAll(filepath.Join(e.Dir, "onnx"), 0o700))
	must(t, os.WriteFile(e.marker(), []byte(`{"voice":"af_heart:0.6,af_bella:0.4"}`), 0o600))
	err := e.Start(context.Background())
	if err == nil || !strings.Contains(err.Error(), filepath.Join("onnx", "engine.log")) {
		t.Fatalf("start: %v", err)
	}
	if b, _ := os.ReadFile(e.logFile()); !strings.Contains(string(b), "boom") {
		t.Errorf("log %q", b)
	}
}

func TestBench(t *testing.T) {
	e := testEngine(t)
	var texts []string
	var mu sync.Mutex
	// Longer than a tick of Windows' clock, so the times it measures aren't 0.
	fakeEngine(t, e.Socket(), &texts, &mu, 40*time.Millisecond)
	r, err := e.Bench(context.Background(), "One.\n\nTwo.")
	if err != nil {
		t.Fatal(err)
	}
	// 2 frames of 4 bytes = 4 samples at 24 kHz
	if r.Started || r.Audio != 166666*time.Nanosecond || r.FirstAudio <= 0 || r.Total < r.FirstAudio || r.RTF() <= 0 {
		t.Errorf("%+v", r)
	}
	if (BenchResult{}).RTF() != 0 {
		t.Error("RTF of nothing")
	}
}

func TestOnlyAmericanEnglishVoices(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("uses POSIX shell script helper")
	}
	e := testEngine(t)
	e.Helper = fakeHelper(t, t.TempDir(), "exit 0")
	for _, voice := range []string{"bm_george", "af_heart:0.5,jf_alpha:0.5"} {
		e.Voice = voice
		if !strings.Contains(e.Status(), "only American English voices") {
			t.Errorf("%s: status %q", voice, e.Status())
		}
		if err := e.Install(context.Background(), &bytes.Buffer{}); err == nil {
			t.Errorf("%s: installed", voice)
		}
		if err := e.Start(context.Background()); err == nil || !strings.Contains(err.Error(), "only American English voices") {
			t.Errorf("%s: start: %v", voice, err)
		}
	}
	e.Voice = "am_adam"
	must(t, e.Install(context.Background(), &bytes.Buffer{}))
	if e.Status() != "" {
		t.Errorf("am_adam: status %q", e.Status())
	}
}
