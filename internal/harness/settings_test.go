package harness

import (
	"maps"
	"slices"
	"strings"
	"testing"
)

// lists is Claude's table with a long setting, which no agent's table has
// now, to cover how one is checked.
var lists = append(slices.Clone(ClaudeSettings),
	Setting{Key: "extra", Label: "Extra", Kind: KindLong, Flag: "--extra"})

func TestSettingsArgs(t *testing.T) {
	got := SettingsArgs(ClaudeSettings, map[string][]string{
		"model":           {" opus "},
		"permission-mode": {"acceptEdits"},
		"effort":          {""},
	})
	want := []string{"--model", "opus", "--permission-mode", "acceptEdits"}
	if !slices.Equal(got, want) {
		t.Errorf("got %q\nwant %q", got, want)
	}
	got = SettingsArgs(ClaudeSettings, map[string][]string{"add-dir": {"/a", " ", "/b"}, "model": {"opus"}, "skip-permissions": {"on"}})
	if want := []string{"--model", "opus", "--add-dir", "/a", "--add-dir", "/b", "--dangerously-skip-permissions"}; !slices.Equal(got, want) {
		t.Errorf("a list and a switch: got %q\nwant %q", got, want)
	}
	if got := SettingsArgs(ClaudeSettings, map[string][]string{"skip-permissions": {"off"}}); len(got) != 0 {
		t.Errorf("a switch that's off: %q", got)
	}
	if args := SettingsArgs(ClaudeSettings, nil); len(args) != 0 {
		t.Errorf("no settings: %q", args)
	}
}

func TestCheckSettings(t *testing.T) {
	ok := map[string][]string{"model": {"opus"}, "effort": {"high"}, "add-dir": {"/a", "/b"}, "extra": {"- be brief"}, "skip-permissions": {"off"}}
	if err := CheckSettings(lists, ok); err != nil {
		t.Errorf("valid: %v", err)
	}
	for _, tc := range []struct {
		values map[string][]string
		want   string
	}{
		{map[string][]string{"flavor": {"red"}}, `no setting "flavor"`},
		{map[string][]string{"effort": {"huge"}}, "one of low, medium"},
		{map[string][]string{"model": {"opus", "sonnet"}}, "takes one value"},
		{map[string][]string{"model": {"--dangerously-skip-permissions"}}, "dash"},
		{map[string][]string{"add-dir": {"-x"}}, "dash"},
		{map[string][]string{"skip-permissions": {"yes"}}, "one of on, off"},
		{map[string][]string{"skip-permissions": {"on", "off"}}, "takes one value"},
		{map[string][]string{"allowed-tools": {"Edit"}}, `no setting "allowed-tools"`},
	} {
		if err := CheckSettings(lists, tc.values); err == nil || !strings.Contains(err.Error(), tc.want) {
			t.Errorf("%v: got %v, want %q", tc.values, err, tc.want)
		}
	}
}

func TestSettingsFor(t *testing.T) {
	if len(SettingsFor("")) == 0 || len(SettingsFor("claude")) == 0 || SettingsFor("terminal") != nil ||
		len(SettingsFor("antigravity")) == 0 {
		t.Error("settings by harness")
	}
	for _, table := range [][]Setting{ClaudeSettings, AntigravitySettings} {
		checkTable(t, table)
	}
}

func checkTable(t *testing.T, table []Setting) {
	t.Helper()
	keys := map[string]bool{}
	for _, s := range table {
		if keys[s.Key] || s.Label == "" || s.Flag == "" || !strings.HasPrefix(s.Flag, "--") {
			t.Errorf("setting %+v", s)
		}
		keys[s.Key] = true
		if (s.Kind == KindChoice || s.Kind == KindSwitch) && len(s.Choices) == 0 {
			t.Errorf("%s has no choices", s.Key)
		}
	}
}

func TestAntigravitySettingsArgs(t *testing.T) {
	got := SettingsArgs(AntigravitySettings, map[string][]string{
		"mode": {"accept-edits"}, "effort": {"high"}, "model": {"gemini-3-flash"}, "sandbox": {"on"}, "skip-permissions": {"on"},
	})
	want := []string{"--model", "gemini-3-flash", "--effort", "high", "--mode", "accept-edits", "--dangerously-skip-permissions", "--sandbox"}
	if !slices.Equal(got, want) {
		t.Errorf("got %q\nwant %q", got, want)
	}
	if err := CheckSettings(AntigravitySettings, map[string][]string{"mode": {"acceptEdits"}}); err == nil ||
		!strings.Contains(err.Error(), "accept-edits, auto, plan") {
		t.Errorf("Claude's mode accepted: %v", err)
	}
	if err := CheckSettings(AntigravitySettings, map[string][]string{"permission-mode": {"plan"}}); err == nil {
		t.Error("a Claude setting accepted")
	}
}

func TestMerge(t *testing.T) {
	harness := map[string][]string{"model": {"opus"}, "skip-permissions": {"on"}, "add-dir": {"/a"}, "effort": {" "}}
	job := map[string][]string{"model": {"sonnet"}, "skip-permissions": {"off"}, "add-dir": {""}}
	got := Merge(harness, job)
	want := map[string][]string{"model": {"sonnet"}, "skip-permissions": {"off"}, "add-dir": {"/a"}}
	if !maps.EqualFunc(got, want, slices.Equal) {
		t.Errorf("got %v\nwant %v", got, want)
	}
	if args := SettingsArgs(ClaudeSettings, got); !slices.Equal(args, []string{"--model", "sonnet", "--add-dir", "/a"}) {
		t.Errorf("a job's off turns off its harness's on: %q", args)
	}
	if Merge(nil, map[string][]string{"model": {""}}) != nil || Tidy(nil) != nil {
		t.Error("nothing left should be nil")
	}
}
