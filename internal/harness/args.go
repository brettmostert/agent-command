package harness

import (
	"fmt"
	"slices"
	"strings"
)

// A harness's Args are any flags its settings don't have. Some flags can't
// go there: acmd sets them itself, or they stop a session running
// interactively, or a setting has them.

// arity is how many values a flag takes.
type arity int

const (
	noValue       arity = iota // a flag alone
	valueRequired              // the next argument is its value
	valueOptional              // the next argument is its value, unless it's a flag
)

// refused is a flag that can't be in a harness's Args, and why.
type refused struct {
	names []string
	arity arity
	why   string
}

const (
	whyInteractive = "acmd runs sessions interactively"
	whyResume      = "acmd resumes a session itself"
	whyHosted      = "acmd hosts the session itself"
)

var claudeRefused = []refused{
	{[]string{"-p", "--print"}, noValue, whyInteractive},
	{[]string{"-r", "--resume"}, valueOptional, whyResume},
	{[]string{"-c", "--continue"}, noValue, whyResume},
	{[]string{"--fork-session"}, noValue, whyResume},
	{[]string{"--from-pr"}, valueOptional, whyResume},
	{[]string{"--teleport"}, valueOptional, whyResume},
	{[]string{"--session-id"}, valueRequired, "acmd sets each session's id"},
	{[]string{"-n", "--name"}, valueRequired, "acmd names the session: give it a name there"},
	{[]string{"--bg", "--background"}, noValue, whyHosted},
	{[]string{"--cloud"}, valueOptional, whyHosted},
	{[]string{"--desktop"}, noValue, whyHosted},
	{[]string{"--tmux"}, noValue, whyHosted},
	{[]string{"-w", "--worktree"}, valueOptional, "a job chooses its own worktree"},
}

var agyRefused = []refused{
	{[]string{"-p", "--print", "--prompt"}, noValue, whyInteractive},
	{[]string{"--conversation"}, valueRequired, whyResume},
	{[]string{"-c", "--continue"}, noValue, whyResume},
	{[]string{"-i", "--prompt-interactive"}, valueRequired, "acmd sends the first prompt itself"},
}

func refusedFor(kind string) []refused {
	switch kind {
	case "", "claude":
		return claudeRefused
	case "antigravity":
		return agyRefused
	}
	return nil
}

// flagName is arg's flag ("--model" for "--model=opus"), and whether its
// value is joined to it. It's "" for an argument that isn't a flag.
func flagName(arg string) (name string, joined bool) {
	if !strings.HasPrefix(arg, "-") || arg == "-" || arg == "--" {
		return "", false
	}
	if name, _, ok := strings.Cut(arg, "="); ok {
		return name, true
	}
	return arg, false
}

// CheckArgs reports the first of a harness's args that it can't take: a
// flag acmd sets itself, or one that stops a session running
// interactively, or one that a setting has.
func CheckArgs(kind string, args []string) error {
	settings := SettingsFor(kind)
	for _, a := range args {
		name, _ := flagName(a)
		if name == "" {
			continue
		}
		if i := slices.IndexFunc(settings, func(s Setting) bool { return s.Flag == name }); i >= 0 {
			return fmt.Errorf("%s is a setting: set %s instead of adding it to the arguments", name, settings[i].Label)
		}
		for _, r := range refusedFor(kind) {
			if slices.Contains(r.names, name) {
				return fmt.Errorf("the arguments can't have %s: %s", name, r.why)
			}
		}
	}
	return nil
}

// MoveArgs takes from a harness's args the flags its settings have, as
// settings, and drops the flags CheckArgs refuses, with their values. rest
// is what stays in args.
func MoveArgs(kind string, args []string) (settings map[string][]string, rest []string) {
	table := SettingsFor(kind)
	settings = map[string][]string{}
	// value is the value of the flag at i: joined, or the next argument.
	value := func(i int, a arity) (string, int) {
		if _, v, ok := strings.Cut(args[i], "="); ok {
			return v, i
		}
		if a == noValue || i+1 >= len(args) {
			return "", i
		}
		if next, _ := flagName(args[i+1]); next != "" && a == valueOptional {
			return "", i
		}
		return args[i+1], i + 1
	}
	for i := 0; i < len(args); i++ {
		name, _ := flagName(args[i])
		if name == "" {
			rest = append(rest, args[i])
			continue
		}
		if j := slices.IndexFunc(table, func(s Setting) bool { return s.Flag == name }); j >= 0 {
			s := table[j]
			if s.Kind == KindSwitch {
				settings[s.Key] = []string{SwitchOn}
				continue
			}
			v, end := value(i, valueRequired)
			i = end
			if s.Kind == KindPaths || s.Kind == KindList {
				settings[s.Key] = append(settings[s.Key], v)
				// Claude's --add-dir takes several folders at once.
				for i+1 < len(args) {
					if next, _ := flagName(args[i+1]); next != "" {
						break
					}
					i++
					settings[s.Key] = append(settings[s.Key], args[i])
				}
				continue
			}
			settings[s.Key] = []string{v}
			continue
		}
		if k := slices.IndexFunc(refusedFor(kind), func(r refused) bool { return slices.Contains(r.names, name) }); k >= 0 {
			_, i = value(i, refusedFor(kind)[k].arity)
			continue
		}
		rest = append(rest, args[i])
	}
	return Tidy(settings), rest
}
