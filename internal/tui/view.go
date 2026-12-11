package tui

import (
	"fmt"
	"strings"

	tea "charm.land/bubbletea/v2"
	"github.com/charmbracelet/x/ansi"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// Styles: plain ANSI, which every terminal draws, Windows' included.
const (
	bold    = "\x1b[1m"
	dim     = "\x1b[2m"
	reverse = "\x1b[7m"
	yellow  = "\x1b[33m"
	reset   = "\x1b[0m"
)

// keysHelp is the bottom line in the list.
const keysHelp = "↑↓/jk move · enter attach (ctrl+] comes back) or fold · ←→ fold · a answer · d changes · n new · / filter · w workspace · v view · s sort · S reverse · A archived · T tailscale · q quit"

// View draws the list in the whole terminal.
func (m Model) View() tea.View {
	v := tea.NewView(m.render())
	v.AltScreen = true
	if m.mode == modeChanges {
		v.MouseMode = tea.MouseModeCellMotion
	}
	return v
}

// render is the screen as text, ANSI styles included.
func (m Model) render() string {
	width := m.width
	if width <= 0 {
		width = 80
	}
	var b strings.Builder
	b.WriteString(bold + m.title() + reset + "\n")
	lines, sel := m.lines(width), m.sel
	if m.mode == modeTailnet {
		lines, sel = m.tailnetLines(width)
	}
	if m.mode == modeChanges {
		lines, sel = m.changesLines(width), 0
	}
	// Room for the title, the status line and the keys.
	room := len(lines)
	if m.height > 0 {
		room = max(m.height-3, 1)
	}
	first := 0
	if sel >= room {
		first = sel - room + 1
	}
	for i := first; i < len(lines) && i < first+room; i++ {
		b.WriteString(lines[i] + "\n")
	}
	b.WriteString(ansi.Truncate(m.status, width, "…") + "\n")
	b.WriteString(dim + ansi.Truncate(m.prompt(), width, "…") + reset)
	return b.String()
}

func (m Model) title() string {
	if !m.loaded {
		return "acmd · loading…"
	}
	if m.mode == modeTailnet {
		return "acmd · Tailscale"
	}
	if m.mode == modeChanges {
		return m.changesTitle()
	}
	t := fmt.Sprintf("acmd · %d sessions", m.total)
	if m.needYou > 0 {
		t += fmt.Sprintf(" · %d need you", m.needYou)
	}
	if w := m.view.Workspace; w != nil {
		if ws := m.workspace(w.Host, w.ID); ws != nil {
			t += " · " + ws.Core().Title()
		}
	} else if len(m.snap.Workspaces) > 1 {
		t += " · all workspaces"
	}
	if m.view.mode() == "list" {
		t += " · list"
	}
	if m.view.sort() != "created" || m.view.Desc {
		t += " · by " + m.view.sort()
		if m.view.Desc {
			t += " ↓"
		}
	}
	if m.view.Archived {
		t += " · archived shown"
	}
	if m.filter != "" {
		t += " · filter: " + m.filter
	}
	if ts := m.snap.Tailscale; ts != nil && ts.Enabled && ts.State == ipc.TailscaleNeedsLogin {
		t += " · Tailscale: sign in (T)"
	}
	return t
}

// lines are the rows, one line each, the selected one reversed.
func (m Model) lines(width int) []string {
	out := make([]string, len(m.rows))
	for i, r := range m.rows {
		var line string
		switch {
		case r.section != "":
			line = bold + r.section + reset
		case r.space != "":
			line = "  " + bold + "▣ " + r.space + reset
		case r.group != "":
			fold := "  "
			if r.isGroup() {
				fold = map[bool]string{true: "▸ ", false: "▾ "}[r.collapsed]
			}
			line = "  " + fold + colored(r.group, r.color)
		default:
			line = "    " + sessionLine(r)
		}
		line = ansi.Truncate(line, width, "…")
		if i == m.sel && r.selectable() {
			line = reverse + ansi.Strip(line) + reset
		}
		out[i] = line
	}
	if len(m.rows) == 1 && m.loaded {
		out = append(out, "    no sessions yet: n starts one")
	}
	return out
}

// sessionLine is a session's name, status and what's waiting.
func sessionLine(r row) string {
	s := r.s
	line := fmt.Sprintf("%-24s %-8s", ansi.Truncate(sessionName(s), 24, "…"), s.Status)
	if r.waiting != nil {
		line += "  " + waitingText(r.waiting)
	} else if s.Status.NeedsAttention() {
		line += "  needs you"
	}
	return line
}

// waitingText is an Inbox item on one line, with its options.
func waitingText(it *core.InboxItem) string {
	text := strings.Join(strings.Fields(it.Text), " ")
	if r := []rune(text); len(r) > 50 {
		text = string(r[:49]) + "…"
	}
	text = it.Kind + ": " + text
	if len(it.Options) > 0 {
		opts := make([]string, len(it.Options))
		for i, o := range it.Options {
			opts[i] = fmt.Sprintf("%d %s", i+1, o)
		}
		text += " (" + strings.Join(opts, " · ") + ")"
	}
	return text
}

// prompt is the bottom line: what to type now, or the keys.
func (m Model) prompt() string {
	switch m.mode {
	case modeFilter:
		return "filter: " + m.input + "▏ (enter keeps it, esc clears it)"
	case modeAnswer:
		return fmt.Sprintf("answer %s: press 1-%d (esc cancels)", m.name(m.item), len(m.item.Options))
	case modeReply:
		return "reply to " + m.name(m.item) + ": " + m.input + "▏ (enter sends, esc cancels)"
	case modeTailnet:
		return tailnetHelp
	case modeChanges:
		if m.ch.inDiff {
			return diffHelp
		}
		return changesHelp
	case modeNew:
		where := "here"
		if m.newOn != "" {
			where = "on " + m.newOn
		}
		return "new session " + where + ", in folder: " + m.input + "▏ (enter starts, esc cancels)"
	}
	return keysHelp
}

// colored draws s in a group color: a theme color in the terminal's own
// ANSI color, a fixed or custom one in 24-bit color. The terminal's
// background isn't known, so a fixed color takes its dark-theme value.
func colored(s, color string) string {
	if hex, ok := core.ColorHex(color, true); ok {
		var r, g, b int
		if _, err := fmt.Sscanf(hex, "#%02x%02x%02x", &r, &g, &b); err == nil {
			return fmt.Sprintf("\x1b[38;2;%d;%d;%dm%s%s", r, g, b, s, reset)
		}
		return s
	}
	base := 30
	name := color
	if after, ok := strings.CutPrefix(color, "bright-"); ok {
		base, name = 90, after
	}
	for i, n := range []string{"black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"} {
		if n == name {
			return fmt.Sprintf("\x1b[%dm%s%s", base+i, s, reset)
		}
	}
	return s
}
