//go:build darwin || linux || windows

package term

import (
	"path/filepath"
	"strings"
)

// interpreters run an agent written as a script; the script names it.
var interpreters = map[string]bool{"node": true, "bun": true, "deno": true, "python": true, "python3": true}

func stripWinExt(name string) string {
	lower := strings.ToLower(name)
	for _, ext := range []string{".exe", ".cmd", ".bat", ".com"} {
		if strings.HasSuffix(lower, ext) {
			return name[:len(name)-len(ext)]
		}
	}
	return name
}

func programName(argv []string) string {
	name := stripWinExt(filepath.Base(argv[0]))
	if interpreters[strings.ToLower(name)] {
		for _, a := range argv[1:] {
			if a != "" && a[0] != '-' {
				return stripWinExt(filepath.Base(a))
			}
		}
	}
	return name
}
