package core

import "strings"

// MaxAutoNameRunes is the length of names derived from prompts.
const MaxAutoNameRunes = 40

// NameFromPrompt derives a session name from the first line of a prompt,
// trimmed to MaxAutoNameRunes with an ellipsis.
func NameFromPrompt(prompt string) string {
	line, _, _ := strings.Cut(strings.TrimSpace(prompt), "\n")
	line = strings.Join(strings.Fields(clean(line, 4096)), " ")
	r := []rune(line)
	if len(r) <= MaxAutoNameRunes {
		return line
	}
	return strings.TrimSpace(string(r[:MaxAutoNameRunes-1])) + "…"
}
