package web

import (
	"embed"
	"encoding/json"
	"io/fs"
	"net/http"
	"path"
	"strings"

	"github.com/brettmostert/agent-command/internal/releasenotes"
)

// The page's files, built from app-web by `make web`. They aren't committed:
// a build without them serves a page that says so.
//
//go:embed all:dist
var built embed.FS

const noPage = `<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><title>Agent Command</title></head>
<body><h1>Agent Command</h1><p>This acmd was built without its web UI. Run <code>make web</code>, then build it again.</p></body></html>
`

func files() http.Handler {
	dist, _ := fs.Sub(built, "dist") // "dist" is a valid path, so it can't fail
	return serveFiles(dist)
}

// releaseNotes are what changed in each version, newest first: the page is
// acmd's own version, so they go with it.
func releaseNotes(w http.ResponseWriter, _ *http.Request) {
	all, err := releasenotes.All()
	if err != nil {
		http.Error(w, err.Error(), http.StatusInternalServerError)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	w.Header().Set("Cache-Control", "no-cache")
	_ = json.NewEncoder(w).Encode(all)
}

// serveFiles serves the page's files. Anything that isn't a file is the page
// itself: it has its own addresses for its views.
func serveFiles(dist fs.FS) http.Handler {
	server := http.FileServerFS(dist)
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodGet && r.Method != http.MethodHead {
			http.Error(w, "refused", http.StatusMethodNotAllowed)
			return
		}
		name := strings.TrimPrefix(path.Clean(r.URL.Path), "/")
		if info, err := fs.Stat(dist, name); name != "" && !strings.HasPrefix(name, ".") && err == nil && !info.IsDir() && name != "index.html" {
			// Vite names these by their content.
			if strings.HasPrefix(name, "assets/") {
				w.Header().Set("Cache-Control", "public, max-age=31536000, immutable")
			} else {
				w.Header().Set("Cache-Control", "no-cache")
			}
			server.ServeHTTP(w, r)
			return
		}
		if strings.HasPrefix(name, "assets/") { // an older build's: the page reloads itself
			http.NotFound(w, r)
			return
		}
		page, err := fs.ReadFile(dist, "index.html")
		if err != nil {
			page = []byte(noPage)
		}
		w.Header().Set("Content-Type", "text/html; charset=utf-8")
		// The page names the files of its build, so an upgrade's shows at once.
		w.Header().Set("Cache-Control", "no-store")
		_, _ = w.Write(page)
	})
}
