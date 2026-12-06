package harness

import (
	"fmt"
	"slices"
	"strings"
)

// Kinds of setting, which say how a form shows one.
const (
	KindText   = "text"   // one line
	KindLong   = "long"   // several lines
	KindChoice = "choice" // one of Choices
	KindList   = "list"   // several values
	KindPath   = "path"   // a file
	KindPaths  = "paths"  // several files or folders
	// KindSwitch is on or off: "on" becomes the flag alone, "off" nothing.
	// A job's "off" turns off its harness's "on".
	KindSwitch = "switch"
)

// Values of a KindSwitch.
const (
	SwitchOn  = "on"
	SwitchOff = "off"
)

// Setting is one setting an agent takes, for a harness's sessions or a
// scheduled job's runs, and the flag it becomes.
type Setting struct {
	Key   string `json:"key"`
	Label string `json:"label"`
	Help  string `json:"help,omitempty"`
	Kind  string `json:"kind"`
	// Choices for KindChoice and KindSwitch; suggestions for KindText.
	Choices []string `json:"choices,omitempty"`
	Flag    string   `json:"flag"`
}

var (
	effort = Setting{Key: "effort", Label: "Effort", Kind: KindChoice, Flag: "--effort",
		Choices: []string{"low", "medium", "high", "xhigh", "max"}}
	switchChoices = []string{SwitchOn, SwitchOff}
)

// ClaudeSettings are Claude Code's settings: the flags used every day, or
// that change the most. Any other flag goes in a harness's Args.
var ClaudeSettings = []Setting{
	{Key: "model", Label: "Model", Kind: KindText, Flag: "--model",
		Help: "An alias for the latest model, or a model's full name. Empty: Claude's default.", Choices: []string{"fable", "opus", "sonnet", "haiku"}},
	effort,
	{Key: "permission-mode", Label: "Permission mode", Kind: KindChoice, Flag: "--permission-mode",
		Help:    "What Claude may do without asking. A run nobody watches stops at the first question.",
		Choices: []string{"manual", "acceptEdits", "auto", "plan", "dontAsk", "bypassPermissions"}},
	{Key: "add-dir", Label: "Extra folders", Kind: KindPaths, Flag: "--add-dir",
		Help: "Folders Claude may read and edit besides the session's own."},
	{Key: "skip-permissions", Label: "Skip permissions", Kind: KindSwitch, Choices: switchChoices, Flag: "--dangerously-skip-permissions",
		Help: "Claude never asks before it acts, whatever the permission mode. Only for a sandbox with no internet access."},
}

// AntigravitySettings are Antigravity's CLI's (agy's) settings: the flags
// used every day, or that change the most. Any other flag goes in a
// harness's Args.
var AntigravitySettings = []Setting{
	{Key: "model", Label: "Model", Kind: KindText, Flag: "--model",
		Help: "A model's name, as `agy models` lists them. Empty: Antigravity's default."},
	effort,
	{Key: "mode", Label: "Mode", Kind: KindChoice, Flag: "--mode",
		Help:    "What Antigravity may do without asking. A run nobody watches stops at the first question.",
		Choices: []string{"accept-edits", "auto", "plan"}},
	{Key: "add-dir", Label: "Extra folders", Kind: KindPaths, Flag: "--add-dir",
		Help: "Folders Antigravity may read and edit besides the session's own."},
	{Key: "skip-permissions", Label: "Skip permissions", Kind: KindSwitch, Choices: switchChoices, Flag: "--dangerously-skip-permissions",
		Help: "Antigravity never asks before it acts, whatever the mode."},
	{Key: "sandbox", Label: "Sandbox", Kind: KindSwitch, Choices: switchChoices, Flag: "--sandbox",
		Help: "Run its terminal commands in a sandbox, with restrictions."},
}

// SettingsFor is a harness's settings for scheduled runs (nil: it has none).
func SettingsFor(harnessName string) []Setting {
	switch harnessName {
	case "", "claude":
		return ClaudeSettings
	case "antigravity":
		return AntigravitySettings
	}
	return nil
}

// CheckSettings reports the first setting that the harness doesn't take, or
// whose value isn't one it allows.
func CheckSettings(settings []Setting, values map[string][]string) error {
	for _, key := range sortedKeys(values) {
		i := slices.IndexFunc(settings, func(s Setting) bool { return s.Key == key })
		if i < 0 {
			return fmt.Errorf("the agent has no setting %q", key)
		}
		s, vs := settings[i], nonEmpty(values[key])
		if len(vs) > 1 && s.Kind != KindList && s.Kind != KindPaths {
			return fmt.Errorf("%s takes one value", s.Label)
		}
		for _, v := range vs {
			if (s.Kind == KindChoice || s.Kind == KindSwitch) && !slices.Contains(s.Choices, v) {
				return fmt.Errorf("%s can't be %q: it's one of %s", s.Label, v, strings.Join(s.Choices, ", "))
			}
			if strings.HasPrefix(v, "-") && s.Kind != KindLong {
				return fmt.Errorf("%s can't start with a dash", s.Label)
			}
		}
	}
	return nil
}

// SettingsArgs turns settings into the harness's flags, in the table's order.
// Lists repeat their flag for each value; a switch that's on is its flag
// alone.
func SettingsArgs(settings []Setting, values map[string][]string) []string {
	var args []string
	for _, s := range settings {
		for _, v := range nonEmpty(values[s.Key]) {
			switch {
			case s.Kind != KindSwitch:
				args = append(args, s.Flag, v)
			case v == SwitchOn:
				args = append(args, s.Flag)
			}
		}
	}
	return args
}

// Merge is base with over's settings in place of its own: a job's on its
// harness's. A setting over leaves empty stays as base has it.
func Merge(base, over map[string][]string) map[string][]string {
	out := map[string][]string{}
	for k, vs := range base {
		if vs = nonEmpty(vs); len(vs) > 0 {
			out[k] = vs
		}
	}
	for k, vs := range over {
		if vs = nonEmpty(vs); len(vs) > 0 {
			out[k] = vs
		}
	}
	if len(out) == 0 {
		return nil
	}
	return out
}

// Tidy is values without empty values, or keys left with none (nil when
// none is left).
func Tidy(values map[string][]string) map[string][]string { return Merge(nil, values) }

func nonEmpty(vs []string) []string {
	var out []string
	for _, v := range vs {
		if v = strings.TrimSpace(v); v != "" {
			out = append(out, v)
		}
	}
	return out
}

func sortedKeys(m map[string][]string) []string {
	keys := make([]string, 0, len(m))
	for k := range m {
		keys = append(keys, k)
	}
	slices.Sort(keys)
	return keys
}
