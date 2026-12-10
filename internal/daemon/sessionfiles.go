package daemon

import (
	"context"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"unicode"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// Files a client sends a session (ipc.OpSessionFile). A web page can't name a
// file on this machine, nor can any client on a host's, so the bytes come here
// and the session's agent is given the path. Only you can read them, and they
// go when the session does.

func (d *Daemon) saveFile(ctx context.Context, f ipc.SessionFile) (ipc.SessionFileSaved, error) {
	var none ipc.SessionFileSaved
	if len(f.Data) > ipc.SessionFileChunk {
		return none, invalid("a part of a file is at most %d KiB", ipc.SessionFileChunk>>10)
	}
	s, err := d.sessionByID(ctx, f.ID)
	if err != nil {
		return none, err
	}
	if s.OnHost() {
		return none, invalid("%s runs on %s: name the host", nameOf(s), s.Host)
	}
	if s.Status == core.StatusArchived {
		return none, invalid("%s is archived", nameOf(s))
	}
	dir := d.cfg.Paths.SessionFiles(s.ID)
	if f.Path != "" {
		return d.addToFile(dir, f)
	}
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return none, err
	}
	name := fileName(f.Name)
	ext := filepath.Ext(name)
	for n := 1; ; n++ {
		path := filepath.Join(dir, name)
		if n > 1 {
			path = filepath.Join(dir, strings.TrimSuffix(name, ext)+"-"+strconv.Itoa(n)+ext)
		}
		file, err := os.OpenFile(path, os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0o600) // #nosec G304 -- fileName leaves no folders
		if errors.Is(err, fs.ErrExist) {
			continue
		}
		if err != nil {
			return none, err
		}
		_, err = file.Write(f.Data)
		return ipc.SessionFileSaved{Path: path}, errors.Join(err, file.Close())
	}
}

// addToFile adds the next part to a file saved in dir.
func (d *Daemon) addToFile(dir string, f ipc.SessionFile) (ipc.SessionFileSaved, error) {
	var none ipc.SessionFileSaved
	path := filepath.Join(dir, filepath.Base(f.Path))
	st, err := os.Lstat(path)
	if path != f.Path || err != nil || !st.Mode().IsRegular() {
		return none, invalid("%s isn't a file saved for this session", f.Path)
	}
	if st.Size()+int64(len(f.Data)) > ipc.SessionFileMax {
		_ = os.Remove(path)
		return none, invalid("a file may be at most %d MB", ipc.SessionFileMax>>20)
	}
	file, err := os.OpenFile(path, os.O_WRONLY|os.O_APPEND, 0o600) // #nosec G304 -- in the session's folder, checked above
	if err != nil {
		return none, err
	}
	_, err = file.Write(f.Data)
	return ipc.SessionFileSaved{Path: path}, errors.Join(err, file.Close())
}

// dropFiles deletes what was saved for a session that's gone.
func (d *Daemon) dropFiles(id string) {
	if id != "" && id == filepath.Base(id) && id != "." && id != ".." {
		_ = os.RemoveAll(d.cfg.Paths.SessionFiles(id))
	}
}

// fileName is name without folders, hidden names or control characters, and
// short enough for any file system.
func fileName(name string) string {
	name = name[strings.LastIndexAny(name, `/\`)+1:]
	name = strings.Map(func(r rune) rune {
		if unicode.IsControl(r) || r == unicode.ReplacementChar {
			return -1
		}
		return r
	}, name)
	name = strings.TrimLeft(strings.TrimSpace(name), ".")
	ext := filepath.Ext(name)
	if len(ext) > 20 {
		ext = ""
	}
	base := strings.TrimSuffix(name, ext)
	for len(base) > 100 {
		r := []rune(base)
		base = string(r[:len(r)-1])
	}
	if base == "" {
		base = "file"
	}
	return base + ext
}
