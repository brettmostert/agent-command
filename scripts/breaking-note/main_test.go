package main

import (
	"strings"
	"testing"
)

const expect = "BREAKING CHANGE: `acmd sort` is gone: `acmd list --sort` sorts."

func TestABreakingPRMustEndWithWhatToExpect(t *testing.T) {
	for name, c := range map[string]struct {
		title, body string
		ok          bool
	}{
		"not breaking":           {"feat: a thing", "## What and why\n\nIt does a thing.", true},
		"not breaking, no body":  {"fix: a thing", "", true},
		"bang, footer last":      {"feat!: drop sort", "## What\n\nSorting moved.\n\n" + expect, true},
		"bang with scope":        {"feat(cli)!: drop sort", "Sorting moved.\n\n" + expect, true},
		"footer, no bang":        {"feat: drop sort", "Sorting moved.\n\n" + expect, true},
		"wrapped footer":         {"feat!: drop sort", "Moved.\n\n" + expect + "\nScripts must change.", true},
		"trailers after it":      {"feat!: drop sort", "Moved.\n\n" + expect + "\nCo-authored-by: A <a@example.com>", true},
		"windows line ends":      {"feat!: drop sort", strings.ReplaceAll("Moved.\n\n"+expect+"\n", "\n", "\r\n"), true},
		"a comment after it":     {"feat!: drop sort", "Moved.\n\n" + expect + "\n\n<!-- a note -->\n", true},
		"bang, no footer":        {"feat!: drop sort", "Sorting moved.", false},
		"bang, empty body":       {"feat!: drop sort", "", false},
		"footer not last":        {"feat!: drop sort", "Moved.\n\n" + expect + "\n\n🤖 Generated with [Claude Code](https://claude.com/claude-code)", false},
		"footer, no bang, early": {"feat: drop sort", expect + "\n\n## Testing\n\nRan it.", false},
		"says nothing":           {"feat!: drop sort", "Moved.\n\nBREAKING CHANGE: yes", false},
		"only in a comment":      {"feat!: drop sort", "Moved.\n\n<!--\nBREAKING CHANGE: what users should expect\n-->", false},
		"hyphenated footer":      {"feat!: drop sort", "Moved.\n\nBREAKING-CHANGE: `acmd sort` is gone.", true},
	} {
		err := check(c.title, c.body)
		if (err == nil) != c.ok {
			t.Errorf("%s: err = %v, want ok = %v", name, err, c.ok)
		}
	}
}
