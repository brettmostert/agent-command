package cli

import (
	"runtime"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/paths"
)

// clientOnly can be set in tests to simulate a client-only host; in production
// client-only mode is opt-in via [daemon] client_only = true (`acmd init --client-only`).
var clientOnly = false

// isClientOnly reports whether this machine runs in client-only mode, either
// because the OS requires it (Windows) or because config.toml opted into
// [daemon] client_only = true.
func isClientOnly(cfg config.Config) bool {
	return clientOnly || cfg.Daemon.ClientOnly
}

// othersCanUse is how doctor tells whether others can use acmd's files: by
// their access lists on Windows, where the mode bits say nothing; nil reads
// the mode bits elsewhere.
var othersCanUse = func() func(string) (string, string, error) {
	if runtime.GOOS == "windows" {
		return paths.OthersCanRead
	}
	return nil
}()
