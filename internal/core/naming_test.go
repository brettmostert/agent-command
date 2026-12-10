package core

import (
	"strings"
	"testing"
)

func TestNameFromPrompt(t *testing.T) {
	tests := map[string]string{
		"":                                "",
		"  fix the bug  ":                 "fix the bug",
		"first line\nsecond line":         "first line",
		"tabs\tand   spaces":              "tabs and spaces",
		"\x1b[31mred\x1b[0m":              "[31mred[0m",
		strings.Repeat("a", 40):           strings.Repeat("a", 40),
		strings.Repeat("a", 41):           strings.Repeat("a", 39) + "…",
		strings.Repeat("é", 50):           strings.Repeat("é", 39) + "…",
		"word " + strings.Repeat("b", 50): "word " + strings.Repeat("b", 34) + "…",
		// A prompt typed in as a paste, as Claude Code's hook gives it.
		"<pasted_content id=\"15ae\">\nTake over from another session.\n</pasted_content>": "Take over from another session.",
		"<pasted_content id=\"9\">fix it</pasted_content>":                                 "fix it",
		"<pasted_content id=\"1\">\n</pasted_content>":                                     "",
	}
	for in, want := range tests {
		if got := NameFromPrompt(in); got != want {
			t.Errorf("NameFromPrompt(%q) = %q, want %q", in, got, want)
		}
	}
}
