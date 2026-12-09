package harness

import (
	"maps"
	"slices"
	"strings"
	"testing"
)

func TestCheckArgs(t *testing.T) {
	ok := [][]string{
		nil,
		{"--chrome", "--agent", "reviewer", "--append-system-prompt", "-p is a word here"},
		{"--fallback-model=sonnet", "--output-format", "json"}, // print-only: harmless
	}
	for _, args := range ok {
		if err := CheckArgs("claude", args); err != nil {
			t.Errorf("%q: %v", args, err)
		}
	}
	if err := CheckArgs("antigravity", []string{"--agent", "x", "--project=p", "-w"}); err != nil {
		t.Errorf("agy has no -w: %v", err)
	}
	for _, tc := range []struct {
		kind string
		args []string
		want string
	}{
		{"claude", []string{"--model", "opus"}, "--model is a setting: set Model"},
		{"claude", []string{"--add-dir=/a"}, "set Extra folders"},
		{"claude", []string{"--dangerously-skip-permissions"}, "set Skip permissions"},
		{"claude", []string{"-p"}, "can't have -p: acmd runs sessions interactively"},
		{"claude", []string{"--resume=abc"}, "can't have --resume"},
		{"claude", []string{"--name", "x"}, "acmd names the session"},
		{"claude", []string{"--bg"}, "hosts the session"},
		{"claude", []string{"-w"}, "makes worktrees itself"},
		{"antigravity", []string{"--sandbox"}, "set Sandbox"},
		{"antigravity", []string{"--mode", "plan"}, "set Mode"},
		{"antigravity", []string{"--conversation", "x"}, "resumes a session"},
		{"antigravity", []string{"-i=hi"}, "first prompt"},
		{"antigravity", []string{"--prompt"}, "interactively"},
	} {
		if err := CheckArgs(tc.kind, tc.args); err == nil || !strings.Contains(err.Error(), tc.want) {
			t.Errorf("%s %q: got %v, want %q", tc.kind, tc.args, err, tc.want)
		}
	}
}

func TestMoveArgs(t *testing.T) {
	for _, tc := range []struct {
		name     string
		kind     string
		args     []string
		settings map[string][]string
		rest     []string
	}{
		{"nothing to move", "claude", []string{"--chrome", "--agent", "x"}, nil, []string{"--chrome", "--agent", "x"}},
		{"a value, joined or not", "claude", []string{"--model", "opus", "--chrome", "--effort=high"},
			map[string][]string{"model": {"opus"}, "effort": {"high"}}, []string{"--chrome"}},
		{"folders, several at once or repeated", "claude", []string{"--add-dir", "/a", "/b", "--ide", "--add-dir=/c"},
			map[string][]string{"add-dir": {"/a", "/b", "/c"}}, []string{"--ide"}},
		{"a switch", "claude", []string{"--dangerously-skip-permissions", "--verbose"},
			map[string][]string{"skip-permissions": {"on"}}, []string{"--verbose"}},
		{"refused flags go, with their values", "claude",
			[]string{"-n", "Work", "--resume", "--chrome", "-w", "tree", "--print", "--session-id=u", "--from-pr"},
			nil, []string{"--chrome"}},
		{"agy", "antigravity", []string{"--sandbox", "--mode", "plan", "--conversation", "c1", "--agent", "a", "-i=go"},
			map[string][]string{"sandbox": {"on"}, "mode": {"plan"}}, []string{"--agent", "a"}},
		{"a value missing at the end", "claude", []string{"--chrome", "--model"}, nil, []string{"--chrome"}},
	} {
		settings, rest := MoveArgs(tc.kind, tc.args)
		if !maps.EqualFunc(settings, tc.settings, slices.Equal) || !slices.Equal(rest, tc.rest) {
			t.Errorf("%s: got %v %q\nwant %v %q", tc.name, settings, rest, tc.settings, tc.rest)
		}
		if err := CheckArgs(tc.kind, rest); err != nil {
			t.Errorf("%s: what's left is refused: %v", tc.name, err)
		}
	}
}
