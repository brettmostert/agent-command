package daemon

import (
	"io"
	"os"
	"path/filepath"
	"slices"
	"strings"

	"github.com/brettmostert/agent-command/internal/ipc"
)

// What themes reads at most: the files are yours, but a client waits for them.
const (
	maxOwnThemes    = 1000
	maxGhosttyBytes = 64 << 10
)

// ghosttyFiles are where this machine's Ghostty keeps its settings, the ones
// that win last, and the folders with your own themes.
func (d *Daemon) ghosttyFiles() (configs, folders []string) {
	dirs := d.cfg.GhosttyDirs
	if home, err := os.UserHomeDir(); err == nil && dirs == nil {
		base := os.Getenv("XDG_CONFIG_HOME")
		if base == "" {
			base = filepath.Join(home, ".config")
		}
		dirs = []string{filepath.Join(base, "ghostty"), filepath.Join(home, "Library", "Application Support", "com.mitchellh.ghostty")}
	}
	for _, dir := range dirs {
		configs = append(configs, filepath.Join(dir, "config"), filepath.Join(dir, "config.ghostty"))
		folders = append(folders, filepath.Join(dir, "themes"))
	}
	// acmd's own overrides come last, as in its apps.
	return append(configs, filepath.Join(d.cfg.Paths.ConfigDir, "ghostty")), folders
}

// themes reads this machine's own Ghostty themes and settings, as they're
// written: a client that draws terminals itself, such as the web UI, shows
// them the same.
func (d *Daemon) themes() ipc.Themes {
	out := ipc.Themes{Themes: []ipc.ThemeFile{}}
	configs, folders := d.ghosttyFiles()
	var text []string
	for _, path := range configs {
		if b, err := readSmall(path); err == nil {
			text = append(text, strings.TrimRight(b, "\n"))
		}
	}
	out.Config = strings.Join(text, "\n")
	seen := map[string]bool{}
	for _, dir := range folders {
		entries, err := os.ReadDir(dir)
		if err != nil {
			continue
		}
		for _, e := range entries {
			if strings.HasPrefix(e.Name(), ".") || seen[e.Name()] || len(out.Themes) == maxOwnThemes {
				continue
			}
			b, err := readSmall(filepath.Join(dir, e.Name()))
			if err != nil {
				continue
			}
			seen[e.Name()] = true
			out.Themes = append(out.Themes, ipc.ThemeFile{Name: e.Name(), Text: b})
		}
	}
	slices.SortFunc(out.Themes, func(x, y ipc.ThemeFile) int { return strings.Compare(strings.ToLower(x.Name), strings.ToLower(y.Name)) })
	return out
}

// readSmall reads a file that's a plain one, up to maxGhosttyBytes.
func readSmall(path string) (string, error) {
	info, err := os.Stat(path) // before opening it: opening a pipe would wait
	if err != nil {
		return "", err
	}
	if !info.Mode().IsRegular() || info.Size() > maxGhosttyBytes {
		return "", os.ErrInvalid
	}
	f, err := os.Open(path) // #nosec G304 -- Ghostty's own files, in the user's folders
	if err != nil {
		return "", err
	}
	defer f.Close()
	b, err := io.ReadAll(io.LimitReader(f, maxGhosttyBytes))
	return string(b), err
}
