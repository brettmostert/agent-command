package tui

import (
	"cmp"
	"fmt"
	"maps"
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
	changesHelp = "↑↓ file · → its diff · e explain the file · t folders/flat · w worktree · ● ▌ not committed · enter attach · esc back"
	diffHelp    = "↑↓ line · n/N block · v select · e explain the selection, or the block · E the file · </> sideways · enter attach · ← files"
)

// pickFile is why a folder can't be asked about, until the next key.
const pickFile = "Go to a file to ask about it"

// changesEvery is how often the changes are read again while they show.
const changesEvery = 2 * time.Second

// changes is the changes screen's state.
type changes struct {
	s        *core.Session
	worktree string // chosen worktree path; "" for the session's own worktree
	diff     *ipc.Diff
	path     string // the chosen file's
	folder   string // the folder the files' cursor is on, if not the chosen file
	closed   map[string]bool
	file     *ipc.DiffFile
	rows     []diffRow
	problem  string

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
	m.ch = changes{s: s, closed: map[string]bool{}, mark: -1, gen: m.ch.gen + 1, ticks: m.ch.ticks + 1}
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
		ask := ipc.DiffRequest{Host: c.s.Host, ID: c.s.ID, Worktree: c.worktree}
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
	if c.folder != "" && !slices.ContainsFunc(m.list(), func(r listRow) bool { return r.folder == c.folder }) {
		c.folder = "" // it has no changes now
	}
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

// listRow is a row of the files: a file, or in the folders view a folder.
type listRow struct {
	file   *ipc.DiffFile // nil for a folder
	folder string        // a folder's path, with the slash at its end
	name   string        // what it shows
	depth  int
	closed bool
	// uncommitted: a file under the folder has changes that aren't committed.
	uncommitted bool
}

// list is the files as they show: flat, or by folder.
func (m Model) list() []listRow {
	if m.ch.diff == nil {
		return nil
	}
	files := m.ch.diff.Files
	if m.folders {
		return folderRows(nil, files, "", 0, m.ch.closed)
	}
	out := make([]listRow, len(files))
	for i := range files {
		out[i] = listRow{file: &files[i], name: files[i].Path, uncommitted: files[i].Uncommitted}
	}
	return out
}

// folderRows adds the files under at, which are in the order of their paths:
// its folders, then its own files. Folders with nothing else in them but one
// folder share a row.
func folderRows(out []listRow, files []ipc.DiffFile, at string, depth int, closed map[string]bool) []listRow {
	var own []listRow
	for i := 0; i < len(files); {
		name, _, isFolder := strings.Cut(files[i].Path[len(at):], "/")
		if !isFolder {
			own = append(own, listRow{file: &files[i], name: name, depth: depth, uncommitted: files[i].Uncommitted})
			i++
			continue
		}
		folder, end := at+name+"/", i+1
		for end < len(files) && strings.HasPrefix(files[end].Path, folder) {
			end++
		}
		// What the first and the last path share, they all do.
		first, last, n := files[i].Path, files[end-1].Path, 0
		for n < min(len(first), len(last)) && first[n] == last[n] {
			n++
		}
		folder = first[:strings.LastIndexByte(first[:n], '/')+1]
		in := files[i:end]
		out = append(out, listRow{folder: folder, name: folder[len(at):], depth: depth, closed: closed[folder],
			uncommitted: slices.ContainsFunc(in, func(f ipc.DiffFile) bool { return f.Uncommitted })})
		if !closed[folder] {
			out = folderRows(out, in, folder, depth+1, closed)
		}
		i = end
	}
	return append(out, own...)
}

// listAt is the row the files' cursor is on, or -1: the folder, or the chosen
// file, or the closed folder it's in.
func (c changes) listAt(rows []listRow) int {
	return slices.IndexFunc(rows, func(r listRow) bool {
		if c.folder != "" {
			return r.folder == c.folder
		}
		return r.file != nil && r.file.Path == c.path || r.closed && strings.HasPrefix(c.path, r.folder)
	})
}

// choose moves the files' cursor to row i, and shows its file.
func (m Model) choose(i int) (Model, tea.Cmd) {
	rows := m.list()
	if i < 0 || i >= len(rows) {
		return m, nil
	}
	c := &m.ch
	c.inDiff = false
	c.folder = rows[i].folder
	if rows[i].file == nil || rows[i].file.Path == c.path {
		return m, nil // a folder leaves the diff that shows
	}
	c.path, c.file, c.rows = rows[i].file.Path, nil, nil
	c.cur, c.off, c.side, c.mark = 0, 0, 0, -1
	c.gen++
	return m, m.readChanges()
}

// fold closes or opens the folder of row r, and puts the cursor on it.
func (m Model) fold(r listRow, closed bool) Model {
	m.ch.folder, m.ch.closed = r.folder, maps.Clone(m.ch.closed)
	m.ch.closed[r.folder] = closed
	return m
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
	case "t":
		m.folders, c.folder = !m.folders, ""
		return m, nil
	case "w":
		return m.nextWorktree()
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
		return m.filesKey(key)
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

// filesKey is a key while the files have them.
func (m Model) filesKey(key string) (tea.Model, tea.Cmd) {
	if m.status == pickFile {
		m.status = ""
	}
	c, rows := &m.ch, m.list()
	at := c.listAt(rows)
	var on listRow
	if at >= 0 {
		on = rows[at]
	}
	switch key {
	case "esc":
		m.mode, m.status = modeList, ""
	case "up", "k":
		return m.choose(at - 1)
	case "down", "j":
		return m.choose(at + 1)
	case "tab":
		c.inDiff = len(c.rows) > 0
	case "right", "l":
		switch {
		case on.folder == "":
			c.inDiff = len(c.rows) > 0
		case on.closed:
			return m.fold(on, false), nil
		default:
			return m.choose(at + 1)
		}
	case "left", "h":
		if on.folder != "" && !on.closed {
			return m.fold(on, true), nil
		}
		// To the folder it's in.
		for i := at - 1; i >= 0; i-- {
			if rows[i].depth < on.depth {
				return m.choose(i)
			}
		}
	case "e":
		if on.folder != "" {
			m.status = pickFile
			return m, nil
		}
		return m.explain(nil)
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
	return m, m.call(ipc.OpSessionExplain, ipc.ExplainRequest{Host: c.s.Host, ID: c.s.ID, Worktree: c.worktree, Path: c.path, Lines: lines},
		"Asked "+sessionName(c.s)+" to explain "+what+": enter attaches to read it")
}

// nextWorktree cycles through the repository's live worktrees when there is
// more than one.
func (m Model) nextWorktree() (Model, tea.Cmd) {
	c := &m.ch
	if c.diff == nil || len(c.diff.Worktrees) < 2 {
		return m, nil
	}
	wts := c.diff.Worktrees
	cur := cmp.Or(c.worktree, c.diff.Root)
	at := slices.IndexFunc(wts, func(w ipc.DiffWorktree) bool { return w.Path == cur })
	next := wts[(at+1)%len(wts)]
	if next.Current {
		c.worktree = ""
	} else {
		c.worktree = next.Path
	}
	c.path, c.folder, c.file, c.rows = "", "", nil, nil
	c.closed = map[string]bool{}
	c.cur, c.off, c.side, c.mark, c.inDiff = 0, 0, 0, -1, false
	c.gen++
	return m, m.readChanges()
}

// changesMouse is the mouse on the changes screen: a click chooses, a drag
// selects lines, a right click asks, and the wheel scrolls.
func (m Model) changesMouse(msg tea.MouseMsg) (tea.Model, tea.Cmd) {
	c, at := &m.ch, msg.Mouse()
	row, inFiles := at.Y-1, at.X < m.filesWidth()
	if row < 0 && !c.dragging || row >= m.changesRoom() && !c.dragging {
		return m, nil
	}
	rows := m.list()
	file, line := m.firstRow(rows)+row, c.off+row
	switch msg.(type) {
	case tea.MouseWheelMsg:
		by := map[tea.MouseButton]int{tea.MouseWheelUp: -3, tea.MouseWheelDown: 3}[at.Button]
		switch {
		case by == 0:
		case inFiles:
			return m.choose(max(min(c.listAt(rows)+by/3, len(rows)-1), 0))
		case len(c.rows) > 0:
			c.off = max(min(c.off+by, len(c.rows)-m.changesRoom()), 0)
			c.cur = max(min(c.cur, c.off+m.changesRoom()-1), c.off)
		}
	case tea.MouseClickMsg:
		switch {
		case at.Button == tea.MouseLeft && inFiles:
			if file < len(rows) && rows[file].folder != "" {
				c.inDiff = false
				return m.fold(rows[file], !rows[file].closed), nil
			}
			return m.choose(file)
		case at.Button == tea.MouseLeft && line < len(c.rows):
			c.inDiff, c.dragging, c.cur, c.mark = true, true, line, -1
		case at.Button == tea.MouseRight && inFiles && file < len(rows) && rows[file].file != nil:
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

// firstRow is the first of the files' rows shown: they scroll to the cursor.
func (m Model) firstRow(rows []listRow) int { return max(m.ch.listAt(rows)-m.changesRoom()+1, 0) }

func (m Model) filesWidth() int {
	width := cmp.Or(m.width, 80)
	return min(max(width/3, 18), 48)
}

func (m Model) changesTitle() string {
	t := "acmd · changes in " + sessionName(m.ch.s)
	d := m.ch.diff
	if d == nil {
		return t
	}
	t += " · " + cmp.Or(clean(d.Branch), "detached") + since(d)
	added, removed, uncommitted := 0, 0, 0
	for _, f := range d.Files {
		added, removed = added+f.Added, removed+f.Removed
		if f.Uncommitted {
			uncommitted++
		}
	}
	more := ""
	if d.Truncated {
		more = "+"
	}
	files := "files"
	if len(d.Files) == 1 {
		files = "file"
	}
	return t + fmt.Sprintf(" · %d%s %s +%d −%d · %d uncommitted", len(d.Files), more, files, added, removed, uncommitted)
}

// since says what a diff compares with.
func since(d *ipc.Diff) string {
	switch d.Base {
	case "":
		return ", no commits yet"
	case "HEAD":
		return " since the last commit"
	}
	return " since " + clean(d.Base)
}

// changesLines are the screen's lines: the files, a rule and the diff.
func (m Model) changesLines(width int) []string {
	c, room := m.ch, m.changesRoom()
	if c.diff == nil || len(c.diff.Files) == 0 {
		text := cmp.Or(c.problem, "Reading the changes…")
		if c.diff != nil && c.problem == "" {
			text = "Nothing has changed" + since(c.diff) + "."
		}
		return []string{ansi.Truncate("  "+clean(text), width, "…")}
	}
	left := m.filesWidth()
	right := max(width-left-2, 1)
	files := m.list()
	first, chosen := m.firstRow(files), c.listAt(files)
	from, to, selecting := c.span()
	out := make([]string, room)
	for i := range out {
		l := ""
		if j := first + i; j < len(files) {
			l = files[j].line(left - 1)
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

// line is the row as it shows, its end kept when it's long: a dot when there's
// something not committed, then a file's status, path and counts, or a folder.
func (r listRow) line(width int) string {
	dot, counts := "  ", ""
	if r.uncommitted {
		dot = yellow + "●" + reset + " "
	}
	mark := "▾"
	if r.closed {
		mark = "▸"
	}
	if f := r.file; f != nil {
		mark = cmp.Or(map[string]string{ipc.FileAdded: "A", ipc.FileModified: "M", ipc.FileDeleted: "D", ipc.FileRenamed: "R",
			ipc.FileConflicted: "!", ipc.FileReverted: "="}[f.Status], "•")
		if f.Untracked {
			mark = "?"
		}
		counts = fmt.Sprintf(" +%d −%d", f.Added, f.Removed)
		if f.Binary {
			counts = " binary"
		}
	}
	in := strings.Repeat("  ", min(r.depth, 6))
	path, room := clean(r.name), max(width-ansi.StringWidth(counts)-len(in)-4, 4)
	if w := ansi.StringWidth(path); w > room {
		path = ansi.TruncateLeft(path, w-room+1, "…")
	}
	return dot + in + mark + " " + path + dim + counts + reset
}

func (c changes) diffLine(r diffRow, width int) string {
	if r.line == nil {
		return " \x1b[36m" + ansi.Truncate(clean(c.file.Hunks[r.hunk].Header), max(width-1, 1), "…") + reset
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
	bar := " "
	if r.line.Uncommitted {
		bar = yellow + "▌" + reset
	}
	text := ansi.TruncateLeft(clean(r.line.Text), c.side, "")
	return bar + dim + number(r.line.Old) + number(r.line.New) + reset + color + ansi.Truncate(sign+" "+text, max(width-11, 1), "…") + reset
}

func whyEmpty(f ipc.DiffFile) string {
	switch {
	case f.Status == ipc.FileReverted:
		return "As it was again: what isn't committed undoes what the commits did."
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
