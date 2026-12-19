package speech

import (
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"

	"github.com/brettmostert/agent-command/internal/paths"
)

// HelperName is the speech engine's binary (helpers/acmd-speech).
const HelperName = "acmd-speech"

// helperFileName is HelperName with the platform executable suffix.
func helperFileName() string {
	if runtime.GOOS == "windows" {
		return HelperName + ".exe"
	}
	return HelperName
}

// executable is os.Executable (swappable in tests).
var executable = os.Executable

// FindHelper locates acmd-speech: $ACMD_SPEECH_HELPER, next to acmd (a
// dev build, Scoop, install.ps1, or release archive), in ../libexec
// (Homebrew or install.sh), then PATH.
func FindHelper() (string, error) {
	isExec := func(p string) bool {
		st, err := os.Stat(p) // #nosec G703 -- acmd's own install paths or the user's override
		return err == nil && !st.IsDir() && paths.IsExecutable(st)
	}
	if p := os.Getenv("ACMD_SPEECH_HELPER"); p != "" {
		if isExec(p) {
			return p, nil
		}
		return "", fmt.Errorf("ACMD_SPEECH_HELPER=%s isn't an executable", p)
	}
	bin := helperFileName()
	if exe, err := executable(); err == nil {
		if resolved, err := filepath.EvalSymlinks(exe); err == nil {
			exe = resolved
		}
		dir := filepath.Dir(exe)
		for _, p := range []string{
			filepath.Join(dir, bin),
			filepath.Join(dir, "..", "libexec", bin),
			filepath.Join(dir, "libexec", bin),
		} {
			if isExec(p) {
				return filepath.Clean(p), nil
			}
		}
	}
	if p, err := exec.LookPath(bin); err == nil {
		return p, nil
	}
	return "", errors.New("acmd's speech engine (acmd-speech) isn't installed next to acmd: reinstall acmd")
}

func (e *Engine) helper() (string, error) {
	if e.Helper != "" {
		return e.Helper, nil
	}
	return FindHelper()
}
