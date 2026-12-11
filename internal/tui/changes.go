package tui

import (
	"cmp"
	"fmt"
	"slices"
	"strings"
	"time"
	"unicode"

	tea "charm.land/bubbletea/v2"
	"github.com/charmbracelet/x/ansi"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// The changes screen (d): what changed in a session's folder, the files on
// the left and the chosen one's diff on the right, and asking the session's
// agent to explain it. The mouse works here too, so the terminal's own text
// selection needs its modifier key (Shift, or Option on macOS).

const (
	changesHelp = "↑↓ file · → its diff · e explain the file · b uncommitted/branch · enter attach · esc back"
	diffHelp    = "↑↓ line · n/N block · v select · e explain the selection, or the block · E the file · </> sideways · enter attach · ← files"
)

// changesEvery is how often the changes are read again while they show.
const changesEvery = 2 * time.Second

// changes is the changes screen's state.
type changes struct {
	s       *core.Session
	compare string
	diff    *ipc.Diff
	path    string // the chosen file's
	file    *ipc.DiffFile
	rows    []diffRow
	problem string

	inDiff     bool // the keys are for the diff, not the files
	cur, off   int  // the diff's line the cursor is on, and the first one shown
	mark       int  // where a selection started; -1 for none
	side       int  // how far the diff is scrolled sideways
	dragging   bool
	gen, ticks int // what a read or a tick was for: older ones are left
}

// diffRow is a line of the diff: a hunk's header, or one of its lines.
type diffRow struct {
	hunk int
	line *ipc.DiffLine // nil for the header
}

type (
	changesMsg struct {
		gen  int
		diff *ipc.Diff
		path string
		file *ipc.DiffFile
		err  error
	}
	changesTickMsg struct{ ticks int }
)

func (m Model) openChanges() (tea.Model, tea.Cmd) {
	s := m.selected()
	if s == nil {
		return m, nil
	}
	m.mode, m.status = modeChanges, ""
	m.ch = changes{s: s, compare: ipc.DiffUncommitted, mark: -1, gen: m.ch.gen + 1, ticks: m.ch.ticks + 1}
	return m, tea.Batch(m.readChanges(), m.changesTick())
}

func (m Model) changesTick() tea.Cmd {
	ticks := m.ch.ticks
	return m.tick(changesEvery, func(time.Time) tea.Msg { return changesTickMsg{ticks} })
}

// readChanges reads the files, then the chosen one's diff: the first one's
// when the chosen one is gone.
func (m Model) readChanges() tea.Cmd {
	c, call := m.ch, m.o.Daemon.Call
	return func() tea.Msg {
		out := changesMsg{gen: c.gen, path: c.path}
		ask := ipc.DiffRequest{Host: c.s.Host, ID: c.s.ID, Compare: c.compare}
		var d ipc.Diff
		if out.err = call(ipc.OpSessionDiff, ask, &d); out.err != nil {
			return out
		}
		out.diff = &d
		if !slices.ContainsFunc(d.Files, func(f ipc.DiffFile) bool { return f.Path == out.path }) {
			out.path = ""
			if len(d.Files) > 0 {
				out.path = d.Files[0].Path
			}
		}
		if out.path != "" {
			ask.Path = out.path
			var one ipc.Diff
			if out.err = call(ipc.OpSessionDiff, ask, &one); out.err == nil && len(one.Files) > 0 {
				out.file = &one.Files[0]
			}
		}
		return out
	}
}

func (m Model) gotChanges(msg changesMsg) Model {
	if msg.gen != m.ch.gen {
		return m
	}
	c := &m.ch
	if c.problem != "" && m.status == "✗ "+c.problem {
		m.status = ""
	}
	c.problem = ""
	if msg.err != nil {
		c.problem = msg.err.Error()
		if msg.diff != nil || c.diff != nil {
			m.status = "✗ " + c.problem // the screen has the files
		}
	}
	if msg.diff == nil {
		return m // what was read before stays
	}
	c.diff = msg.diff
	if msg.path != c.path {
		c.cur, c.off, c.side = 0, 0, 0
	}
	was := c.rows
	c.path, c.file, c.rows = msg.path, msg.file, rowsOf(msg.file)
	if !slices.EqualFunc(was, c.rows, func(a, b diffRow) bool {
		return a.hunk == b.hunk && (a.line == nil) == (b.line == nil) && (a.line == nil || *a.line == *b.line)
	}) {
		c.mark, c.dragging = -1, false // the lines that were selected may be others now
	}
	c.inDiff = c.inDiff && len(c.rows) > 0
	m.showLine(c.cur)
	return m
}

func rowsOf(f *ipc.DiffFile) []diffRow {
	var out []diffRow
	if f == nil {
		return nil
	}
	for i := range f.Hunks {
		out = append(out, diffRow{hunk: i})
		for j := range f.Hunks[i].Lines {
			out = append(out, diffRow{hunk: i, line: &f.Hunks[i].Lines[j]})
		}
	}
	return out
}

// choose shows the file at i of the list.
func (m Model) choose(i int) (Model, tea.Cmd) {
	if m.ch.diff == nil || i < 0 || i >= len(m.ch.diff.Files) || m.ch.diff.Files[i].Path == m.ch.path {
		return m, nil
	}
	c := &m.ch
	c.path, c.file, c.rows, c.inDiff = m.ch.diff.Files[i].Path, nil, nil, false
	c.cur, c.off, c.side, c.mark = 0, 0, 0, -1
	c.gen++
	return m, m.readChanges()
}

// chosen is the chosen file's place in the list, or -1.
func (c changes) chosen() int {
	if c.diff == nil {
		return -1
	}
	return slices.IndexFunc(c.diff.Files, func(f ipc.DiffFile) bool { return f.Path == c.path })
}

// changesRoom is how many lines the files and the diff have.
func (m Model) changesRoom() int {
	if m.height <= 0 {
		return 20
	}
	return max(m.height-3, 1)
}

// showLine puts the cursor on line i of the diff, and scrolls to it.
func (m *Model) showLine(i int) {
	c, room := &m.ch, m.changesRoom()
	c.cur = max(min(i, len(c.rows)-1), 0)
	c.off = max(min(c.off, c.cur), c.cur-room+1, 0)
}

func (m Model) changesKey(key string) (tea.Model, tea.Cmd) {
	c := &m.ch
	switch key { // the same in the files and the diff
	case "q", "d":
		m.mode, m.status = modeList, ""
		return m, nil
	case "b":
		c.compare = map[string]string{ipc.DiffBranch: ipc.DiffUncommitted}[c.compare]
		c.compare = cmp.Or(c.compare, ipc.DiffBranch)
		c.diff, c.file, c.rows, c.inDiff, c.mark, c.problem = nil, nil, nil, false, -1, ""
		c.gen++
		return m, m.readChanges()
	case "r":
		return m, m.readChanges()
	case "E":
		return m.explain(nil)
	case "enter":
		if m.o.Attach == nil {
			return m, nil
		}
		return m, m.exec(m.o.Attach(*ipc.SessionOf(c.s)), func(err error) tea.Msg { return attachedMsg{err} })
	}
	if !c.inDiff {
		switch key {
		case "esc":
			m.mode, m.status = modeList, ""
		case "up", "k":
			return m.choose(c.chosen() - 1)
		case "down", "j":
			return m.choose(c.chosen() + 1)
		case "right", "l", "tab":
			c.inDiff = len(c.rows) > 0
		case "e":
			return m.explain(nil)
		}
		return m, nil
	}
	page := max(m.changesRoom()-1, 1)
	switch key {
	case "esc":
		if c.mark >= 0 {
			c.mark = -1
		} else {
			c.inDiff = false
		}
	case "left", "h", "tab":
		c.inDiff, c.mark = false, -1
	case "up", "k":
		m.showLine(c.cur - 1)
	case "down", "j":
		m.showLine(c.cur + 1)
	case "pgup":
		m.showLine(c.cur - page)
	case "pgdown", "space":
		m.showLine(c.cur + page)
	case "home", "g":
		m.showLine(0)
	case "end", "G":
		m.showLine(len(c.rows) - 1)
	case "n", "N":
		for i := c.cur; i >= 0 && i < len(c.rows); i += map[string]int{"n": 1, "N": -1}[key] {
			if i != c.cur && c.rows[i].line == nil {
				m.showLine(i)
				break
			}
		}
	case "<", "shift+left":
		c.side = max(c.side-8, 0)
	case ">", "shift+right":
		c.side += 8
	case "v":
		if c.mark >= 0 {
			c.mark = -1
		} else {
			c.mark = c.cur
		}
	case "e":
		return m.explain(c.picked(c.cur))
	}
	return m, nil
}

// span is the selection, or nothing (ok false).
func (c changes) span() (from, to int, ok bool) {
	if c.mark < 0 || c.mark >= len(c.rows) {
		return 0, 0, false
	}
	return min(c.mark, c.cur), max(c.mark, c.cur), true
}

// picked are the lines to ask about at line i of the diff: the selection's
// when it's in it, else its whole block's.
func (c changes) picked(i int) []ipc.DiffLine {
	if i < 0 || i >= len(c.rows) {
		return nil
	}
	from, to, ok := c.span()
	in := ok && i >= from && i <= to
	var out []ipc.DiffLine
	for j, r := range c.rows {
		if r.line != nil && (in && j >= from && j <= to || !in && r.hunk == c.rows[i].hunk) {
			out = append(out, *r.line)
		}
	}
	return out
}

// explain asks the session's agent about some lines of the file, or with
// none, the whole file.
func (m Model) explain(lines []ipc.DiffLine) (tea.Model, tea.Cmd) {
	c := &m.ch
	if c.path == "" {
		return m, nil
	}
	what := clean(c.path)
	if len(lines) > 0 {
		what = fmt.Sprintf("%d lines of %s", len(lines), what)
	}
	c.mark = -1
	m.status = "Asking…"
	return m, m.call(ipc.OpSessionExplain, ipc.ExplainRequest{Host: c.s.Host, ID: c.s.ID, Compare: c.compare, Path: c.path, Lines: lines},
		"Asked "+sessionName(c.s)+" to explain "+what+": enter attaches to read it")
}

// changesMouse is the mouse on the changes screen: a click chooses, a drag
// selects lines, a right click asks, and the wheel scrolls.
func (m Model) changesMouse(msg tea.MouseMsg) (tea.Model, tea.Cmd) {
	c, at := &m.ch, msg.Mouse()
	row, inFiles := at.Y-1, at.X < m.filesWidth()
	if row < 0 && !c.dragging || row >= m.changesRoom() && !c.dragging {
		return m, nil
	}
	file, line := m.firstFile()+row, c.off+row
	switch msg.(type) {
	case tea.MouseWheelMsg:
		by := map[tea.MouseButton]int{tea.MouseWheelUp: -3, tea.MouseWheelDown: 3}[at.Button]
		switch {
		case by == 0:
		case inFiles:
			return m.choose(max(min(c.chosen()+by/3, m.files()-1), 0))
		case len(c.rows) > 0:
			c.off = max(min(c.off+by, len(c.rows)-m.changesRoom()), 0)
			c.cur = max(min(c.cur, c.off+m.changesRoom()-1), c.off)
		}
	case tea.MouseClickMsg:
		switch {
		case at.Button == tea.MouseLeft && inFiles:
			c.inDiff = false
			return m.choose(file)
		case at.Button == tea.MouseLeft && line < len(c.rows):
			c.inDiff, c.dragging, c.cur, c.mark = true, true, line, -1
		case at.Button == tea.MouseRight && inFiles && file < m.files():
			// The file itself, so nothing waits for its diff.
			m, read := m.choose(file)
			next, ask := m.explain(nil)
			return next, tea.Batch(read, ask)
		case at.Button == tea.MouseRight && !inFiles && line < len(c.rows):
			return m.explain(c.picked(line))
		}
	case tea.MouseMotionMsg:
		if c.dragging && len(c.rows) > 0 {
			if c.mark < 0 {
				c.mark = c.cur
			}
			m.showLine(line)
		}
	case tea.MouseReleaseMsg:
		c.dragging = false
	}
	return m, nil
}

func (m Model) files() int {
	if m.ch.diff == nil {
		return 0
	}
	return len(m.ch.diff.Files)
}

// firstFile is the first file shown: the list scrolls to the chosen one.
func (m Model) firstFile() int { return max(m.ch.chosen()-m.changesRoom()+1, 0) }

func (m Model) filesWidth() int {
	width := cmp.Or(m.width, 80)
	return min(max(width/3, 18), 48)
}

func (m Model) changesTitle() string {
	t := "acmd · changes in " + sessionName(m.ch.s)
	d := m.ch.diff
	if m.ch.compare == ipc.DiffBranch {
		t += " · branch"
	} else {
		t += " · uncommitted"
	}
	if d == nil {
		return t
	}
	if d.Branch != "" {
		t += " · " + clean(d.Branch)
	}
	if d.Compare == ipc.DiffBranch && d.Base != "" {
		t += " since " + clean(d.Base)
	}
	added, removed := 0, 0
	for _, f := range d.Files {
		added, removed = added+f.Added, removed+f.Removed
	}
	more := ""
	if d.Truncated {
		more = "+"
	}
	files := "files"
	if len(d.Files) == 1 {
		files = "file"
	}
	return t + fmt.Sprintf(" · %d%s %s +%d −%d", len(d.Files), more, files, added, removed)
}

// changesLines are the screen's lines: the files, a rule and the diff.
func (m Model) changesLines(width int) []string {
	c, room := m.ch, m.changesRoom()
	if c.diff == nil || len(c.diff.Files) == 0 {
		text := cmp.Or(c.problem, "Reading the changes…")
		if c.diff != nil && c.problem == "" {
			text = "Nothing has changed."
		}
		return []string{ansi.Truncate("  "+clean(text), width, "…")}
	}
	left := m.filesWidth()
	right := max(width-left-2, 1)
	first, chosen := m.firstFile(), c.chosen()
	from, to, selecting := c.span()
	out := make([]string, room)
	for i := range out {
		l := ""
		if j := first + i; j < len(c.diff.Files) {
			l = fileLine(c.diff.Files[j], left-1)
			if j == chosen {
				l = lit(l, left-1, !c.inDiff)
			}
		}
		r := ""
		if j := c.off + i; j < len(c.rows) {
			r = c.diffLine(c.rows[j], right)
			if c.inDiff && j == c.cur || selecting && j >= from && j <= to {
				r = lit(r, right, true)
			}
		} else if i == 0 && c.file != nil && len(c.rows) == 0 {
			r = dim + ansi.Truncate(whyEmpty(*c.file), right, "…") + reset
		} else if i > 0 && j == len(c.rows) && c.file != nil && c.file.Truncated {
			r = dim + "This diff is too large to show in full." + reset
		}
		out[i] = l + strings.Repeat(" ", max(left-ansi.StringWidth(l), 0)) + dim + "│ " + reset + r
	}
	return out
}

// lit marks a line as the one chosen: reversed across its side, or bold when
// the keys are for the other side.
func lit(line string, width int, on bool) string {
	line = ansi.Strip(line)
	if !on {
		return bold + line + reset
	}
	return reverse + line + strings.Repeat(" ", max(width-ansi.StringWidth(line), 0)) + reset
}

// fileLine is a file with its status and counts, its end kept when it's long.
func fileLine(f ipc.DiffFile, width int) string {
	mark := map[string]string{ipc.FileAdded: "A", ipc.FileModified: "M", ipc.FileDeleted: "D", ipc.FileRenamed: "R", ipc.FileConflicted: "!"}[f.Status]
	if f.Untracked {
		mark = "?"
	}
	counts := fmt.Sprintf(" +%d −%d", f.Added, f.Removed)
	if f.Binary {
		counts = " binary"
	}
	path, room := clean(f.Path), max(width-ansi.StringWidth(counts)-2, 4)
	if w := ansi.StringWidth(path); w > room {
		path = ansi.TruncateLeft(path, w-room+1, "…")
	}
	return cmp.Or(mark, "•") + " " + path + dim + counts + reset
}

func (c changes) diffLine(r diffRow, width int) string {
	if r.line == nil {
		return "\x1b[36m" + ansi.Truncate(clean(c.file.Hunks[r.hunk].Header), width, "…") + reset
	}
	number := func(n int) string {
		if n == 0 {
			return "     "
		}
		return fmt.Sprintf("%4d ", n)
	}
	sign, color := " ", ""
	switch r.line.Kind {
	case ipc.LineAdd:
		sign, color = "+", "\x1b[32m"
	case ipc.LineDelete:
		sign, color = "-", "\x1b[31m"
	case ipc.LineNote:
		sign, color = `\`, dim
	}
	text := ansi.TruncateLeft(clean(r.line.Text), c.side, "")
	return dim + number(r.line.Old) + number(r.line.New) + reset + color + ansi.Truncate(sign+" "+text, max(width-10, 1), "…") + reset
}

func whyEmpty(f ipc.DiffFile) string {
	switch {
	case f.Binary:
		return "A binary file: its changes can't be shown."
	case f.Truncated:
		return "Too large to show."
	case f.OldPath != "":
		return "Renamed from " + clean(f.OldPath) + ", with no other changes."
	case f.Status == ipc.FileModified:
		return "Only the file's mode changed."
	}
	return "An empty file."
}

// clean is text from a repo as it's safe to draw: tabs as spaces, and no
// control characters, which could move the cursor or set the terminal.
func clean(s string) string {
	s = strings.ReplaceAll(strings.TrimRight(s, "\r"), "\t", "    ")
	return strings.Map(func(r rune) rune {
		if unicode.IsControl(r) || unicode.Is(unicode.Bidi_Control, r) {
			return '·'
		}
		return r
	}, s)
}
