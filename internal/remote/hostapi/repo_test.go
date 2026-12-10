package hostapi

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/brettmostert/agent-command/internal/remote/api"
)

func TestListFoldersSaysWhichRepoItsIn(t *testing.T) {
	home := t.TempDir()
	repo := filepath.Join(home, "app")
	for _, dir := range []string{filepath.Join(repo, ".git"), filepath.Join(repo, "src", "web"), filepath.Join(home, "notes")} {
		if err := os.MkdirAll(dir, 0o700); err != nil {
			t.Fatal(err)
		}
	}
	for path, want := range map[string]string{"app": repo, "app/src/web": repo, "notes": ""} {
		got, err := ListFolders(home, api.FolderPath{Path: path})
		if err != nil || got.Repo != want {
			t.Errorf("%s: repo %q (%v), want %q", path, got.Repo, err, want)
		}
	}
}
