package core

import (
	"regexp"
	"strings"
)

// MaxAutoNameRunes is the length of names derived from prompts.
const MaxAutoNameRunes = 40

// pasteTag is the tag Claude Code wraps pasted text in, as a prompt reaches
// its hooks: <pasted_content id="15ae"> … </pasted_content>. acmd types
// prompts in as pastes, so a session it sends one to gets them.
var pasteTag = regexp.MustCompile(`</?pasted_content\b[^>]*>`)

// NameFromPrompt derives a session name from the first line of a prompt,
// trimmed to MaxAutoNameRunes with an ellipsis. Paste tags are left out.
func NameFromPrompt(prompt string) string {
	prompt = pasteTag.ReplaceAllString(prompt, "")
	line, _, _ := strings.Cut(strings.TrimSpace(prompt), "\n")
	line = strings.Join(strings.Fields(clean(line, 4096)), " ")
	r := []rune(line)
	if len(r) <= MaxAutoNameRunes {
		return line
	}
	return strings.TrimSpace(string(r[:MaxAutoNameRunes-1])) + "…"
}
