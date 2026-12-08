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
	}
	for in, want := range tests {
		if got := NameFromPrompt(in); got != want {
			t.Errorf("NameFromPrompt(%q) = %q, want %q", in, got, want)
		}
	}
}
