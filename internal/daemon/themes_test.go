package daemon

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/ipc"
)

func TestThemes(t *testing.T) {
	p := testPaths(t)
	dir := t.TempDir()
	p.ConfigDir = t.TempDir()
	write := func(path, text string) {
		t.Helper()
		must(t, os.MkdirAll(filepath.Dir(path), 0o700))
		must(t, os.WriteFile(path, []byte(text), 0o600))
	}
	write(filepath.Join(dir, "config"), "theme = Mine\n")
	write(filepath.Join(dir, "themes", "Mine"), "background = #101010\n")
	write(filepath.Join(dir, "themes", "another"), "background = #202020\n")
	write(filepath.Join(dir, "themes", ".hidden"), "x")
	write(filepath.Join(dir, "themes", "huge"), strings.Repeat("x", maxGhosttyBytes+1))
	must(t, os.Mkdir(filepath.Join(dir, "themes", "folder"), 0o700))
	write(filepath.Join(p.ConfigDir, "ghostty"), "theme = another\n")

	start(t, p, func(c *Config) { c.GhosttyDirs = []string{dir, filepath.Join(dir, "gone")} })
	c := dial(t, p)
	var got ipc.Themes
	must(t, c.Call(ipc.OpThemes, nil, &got))
	if len(got.Themes) != 2 || got.Themes[0].Name != "another" || got.Themes[1].Text != "background = #101010\n" {
		t.Errorf("themes: %+v", got.Themes)
	}
	if got.Config != "theme = Mine\ntheme = another" {
		t.Errorf("config: %q, want acmd's own last", got.Config)
	}
}
