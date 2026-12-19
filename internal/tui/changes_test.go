package tui

import (
	"errors"
	"fmt"
	"strings"
	"testing"

	tea "charm.land/bubbletea/v2"

	"github.com/brettmostert/agent-command/internal/ipc"
)

// sampleDiff is api's changes: a file that's committed in part, one that's
// committed and one that's new.
func sampleDiff() ipc.Diff {
	line := func(kind string, o, n int, text string) ipc.DiffLine {
		return ipc.DiffLine{Kind: kind, Old: o, New: n, Text: text}
	}
	mine := line(ipc.LineAdd, 0, 10, "ten")
	mine.Uncommitted = true
	var d ipc.Diff
	d.Branch, d.Base = "fix", "origin/main"
	d.Files = []ipc.DiffFile{
		{Path: "auth/token.go", Status: ipc.FileModified, Uncommitted: true, Added: 2, Removed: 1, Hunks: []ipc.DiffHunk{
			{Header: "@@ -1,2 +1,2 @@ func a()", Lines: []ipc.DiffLine{line(ipc.LineContext, 1, 1, "\tkeep"), line(ipc.LineDelete, 2, 0, "old"), line(ipc.LineAdd, 0, 2, "new \x1b[2J")}},
			{Header: "@@ -9 +9,2 @@", Lines: []ipc.DiffLine{line(ipc.LineContext, 9, 9, "nine"), mine}},
		}},
		{Path: "committed.go", Status: ipc.FileAdded, Added: 1, Hunks: []ipc.DiffHunk{{Header: "@@ -0,0 +1 @@", Lines: []ipc.DiffLine{line(ipc.LineAdd, 0, 1, "c")}}}},
		{Path: "logo.png", Status: ipc.FileAdded, Untracked: true, Uncommitted: true, Binary: true},
	}
	return d
}

func changesHarness(t *testing.T) *harness {
	t.Helper()
	h := newHarness(t, sampleSnapshot())
	h.d.diff = sampleDiff()
	h.key("d")
	return h
}

// lastCall is the last change asked of the daemon.
func (h *harness) lastCall() string {
	c := h.d.called()
	if len(c) == 0 {
		return ""
	}
	return c[len(c)-1]
}

func (h *harness) wants(texts ...string) {
	h.t.Helper()
	s := h.screen()
	for _, x := range texts {
		if !strings.Contains(s, x) {
			h.t.Errorf("no %q on:\n%s", x, s)
		}
	}
}

func TestChangesShowsTheFilesAndTheirDiffs(t *testing.T) {
	h := changesHarness(t)
	h.wants("changes in api · fix since origin/main · 3 files +3 −1 · 2 uncommitted", "● M auth/token.go +2 −1", "  A committed.go +1 −0", "● ? logo.png binary",
		"@@ -1,2 +1,2 @@ func a()", "    2      - old", "▌       10 + ten")
	// What's in a file can't draw on the terminal.
	if strings.Contains(h.m.View().Content, "\x1b[2J") || !strings.Contains(h.screen(), "new ·[2J") {
		t.Errorf("a control character was drawn:\n%q", h.m.View().Content)
	}
	if h.m.View().MouseMode == tea.MouseModeNone {
		t.Error("the mouse is off")
	}
	h.key("down")
	h.wants("+ c")
	h.key("down")
	h.wants("A binary file")
	h.key("esc")
	if !strings.Contains(h.screen(), "sessions") || h.m.View().MouseMode != tea.MouseModeNone {
		t.Errorf("esc doesn't go back:\n%s", h.screen())
	}
}

func TestExplainFromTheKeyboard(t *testing.T) {
	h := changesHarness(t)
	h.key("e")
	if got, want := h.lastCall(), ipc.OpSessionExplain+` {"id":"L1","path":"auth/token.go"}`; got != want {
		t.Errorf("the file: %s", got)
	}
	h.wants("Asked api to explain auth/token.go")
	// The block the cursor is on.
	h.key("right", "n", "j", "e")
	if got := h.lastCall(); !strings.HasSuffix(got, `"lines":[{"kind":"context","old":9,"new":9,"text":"nine"},{"kind":"add","new":10,"text":"ten","uncommitted":true}]}`) {
		t.Errorf("the block: %s", got)
	}
	// The lines selected, whichever way.
	h.key("g", "j", "j", "j", "v", "k", "e")
	if got := h.lastCall(); !strings.Contains(got, `"lines":[{"kind":"delete","old":2,"text":"old"},{"kind":"add"`) || strings.Contains(got, "keep") {
		t.Errorf("the selection: %s", got)
	}
	h.d.fail = errors.New("api is waiting for your answer: answer it first")
	h.key("E")
	h.wants("✗ api is waiting for your answer")
	h.d.fail = nil
	h.key("enter")
	if len(h.execs) != 1 || h.execs[0].(fakeExec).id != "L1" {
		t.Errorf("enter attached %v", h.execs)
	}
}

func TestChangesWithTheMouse(t *testing.T) {
	h := changesHarness(t)
	in := h.m.filesWidth() + 5 // a column in the diff
	at := func(x, y int, b tea.MouseButton) tea.Mouse { return tea.Mouse{X: x, Y: y, Button: b} }
	// Line 0 is the title, then the first block's header and lines.
	h.send(tea.MouseClickMsg(at(in, 3, tea.MouseRight)))
	if got := h.lastCall(); !strings.Contains(got, "keep") || strings.Contains(got, "nine") {
		t.Errorf("a right click asks about the block: %s", got)
	}
	h.send(tea.MouseClickMsg(at(in, 3, tea.MouseLeft)))
	h.send(tea.MouseMotionMsg(at(in, 4, tea.MouseLeft)))
	h.send(tea.MouseReleaseMsg(at(in, 4, tea.MouseLeft)))
	h.send(tea.MouseClickMsg(at(in, 3, tea.MouseRight)))
	if got := h.lastCall(); strings.Contains(got, "keep") || !strings.Contains(got, `"text":"old"`) {
		t.Errorf("a drag selects lines: %s", got)
	}
	h.send(tea.MouseClickMsg(at(2, 3, tea.MouseLeft)))
	h.wants("A binary file")
	h.send(tea.MouseClickMsg(at(2, 1, tea.MouseRight)))
	if got := h.lastCall(); !strings.HasSuffix(got, `"path":"auth/token.go"}`) {
		t.Errorf("a right click on a file: %s", got)
	}
	n := len(h.d.called())
	h.send(tea.MouseClickMsg(at(2, 20, tea.MouseRight))) // under the files
	h.send(tea.MouseClickMsg(at(in, 29, tea.MouseRight)))
	h.send(tea.MouseWheelMsg(at(2, 1, tea.MouseWheelDown)))
	h.wants("+ c")
	if len(h.d.called()) != n {
		t.Errorf("clicks on nothing asked %s", h.lastCall())
	}
}

func TestChangesAreReadAgainAndKeepYourPlace(t *testing.T) {
	h := changesHarness(t)
	d := h.d.diff
	long := ipc.DiffHunk{Header: "@@ long @@"}
	for i := 1; i <= 100; i++ {
		long.Lines = append(long.Lines, ipc.DiffLine{Kind: ipc.LineAdd, New: i, Text: fmt.Sprintf("line %d.", i)})
	}
	d.Files = append(d.Files, ipc.DiffFile{Path: "z.go", Status: ipc.FileAdded, Added: 100, Hunks: []ipc.DiffHunk{long}})
	h.d.diff = d
	h.send(h.ticks[len(h.ticks)-1])
	h.key("down", "down", "down", "right", "pgdown", "pgdown", "v", "j")
	h.wants("line 53.")
	cur := h.m.ch.cur
	h.send(h.ticks[len(h.ticks)-1])
	if h.m.ch.cur != cur || h.m.ch.mark < 0 {
		t.Errorf("a read with nothing new moved the cursor or lost the selection")
	}
	long.Lines[0].Text = "changed"
	h.send(h.ticks[len(h.ticks)-1])
	if h.m.ch.cur != cur || h.m.ch.mark >= 0 {
		t.Error("a selection stays only while its lines do")
	}
	h.key("G")
	h.wants("line 100.")
	h.send(tea.MouseWheelMsg{X: 100, Y: 5, Button: tea.MouseWheelUp})
	if strings.Contains(h.screen(), "line 100.") {
		t.Error("the wheel doesn't scroll the diff")
	}

	// It's no longer read once it's closed, and an answer from before is left.
	old, stale := h.ticks[len(h.ticks)-1], h.m.readChanges()
	h.key("q")
	n := len(h.ticks)
	h.send(old)
	if len(h.ticks) != n {
		t.Error("it's still read after it's closed")
	}
	h.d.diff = sampleDiff()
	h.key("d")
	h.send(stale())
	h.wants("3 files")
}

func TestChangesThatCantBeRead(t *testing.T) {
	h := newHarness(t, sampleSnapshot())
	h.d.fail = errors.New("/w isn't in a git repository")
	h.key("d")
	h.wants("/w isn't in a git repository")
	h.key("e", "right", "down")
	h.d.fail = nil
	h.d.diff = ipc.Diff{Base: "main"}
	h.key("r")
	h.wants("Nothing has changed since main.")
}

func TestChangesFitANarrowTerminal(t *testing.T) {
	h := changesHarness(t)
	h.send(tea.WindowSizeMsg{Width: 40, Height: 8})
	h.key("right", "j")
	for _, l := range strings.Split(h.screen(), "\n")[1:] {
		if n := len([]rune(l)); n > 40 {
			t.Errorf("%d wide: %q", n, l)
		}
	}
	h.wants("…")
}

// With the files there, why a read fails is on the status line until one works.
func TestChangesSayWhyTheyCantBeReadAgain(t *testing.T) {
	h := changesHarness(t)
	h.d.fail = errors.New("studio isn't connected")
	h.key("r")
	h.wants("✗ studio isn't connected", "auth/token.go", "- old")
	h.d.fail = nil
	h.key("r")
	if strings.Contains(h.screen(), "studio") {
		t.Errorf("it still says so:\n%s", h.screen())
	}
}

func TestChangesByFolder(t *testing.T) {
	h := newHarness(t, sampleSnapshot())
	for i, p := range []string{"app/Sources/Main/a.go", "app/Sources/Main/b.go", "app/z.go", "docs/deep/er/x.md", "top.go"} {
		h.d.diff.Files = append(h.d.diff.Files, ipc.DiffFile{Path: p, Status: ipc.FileModified, Uncommitted: i == 1,
			Hunks: []ipc.DiffHunk{{Header: "@@ " + p}}})
	}
	h.key("d")
	h.wants("M app/Sources/Main/a.go")
	h.key("t")
	rows := func() string {
		var out []string
		for _, l := range strings.Split(h.screen(), "\n")[1:] {
			l, _, _ = strings.Cut(l, "│")
			if l = strings.TrimRight(strings.ReplaceAll(l, " +0 −0", ""), " "); l != "" && !strings.Contains(l, "↑↓") {
				out = append(out, l)
			}
		}
		return strings.Join(out, "\n")
	}
	same := func(want string) {
		t.Helper()
		if got := rows(); got != want {
			t.Errorf("files:\n%s\nwant:\n%s", got, want)
		}
	}
	same("● ▾ app/\n●   ▾ Sources/Main/\n      M a.go\n●     M b.go\n    M z.go\n  ▾ docs/deep/er/\n    M x.md\n  M top.go")
	// Left goes to the file's folder and closes it; its file still shows.
	h.key("left", "left")
	same("● ▾ app/\n●   ▸ Sources/Main/\n    M z.go\n  ▾ docs/deep/er/\n    M x.md\n  M top.go")
	h.wants("@@ app/Sources/Main/a.go")
	h.key("e")
	h.wants("Go to a file to ask about it")
	h.key("down")
	h.wants("@@ app/z.go")
	h.key("left", "left")
	same("● ▸ app/\n  ▾ docs/deep/er/\n    M x.md\n  M top.go")
	h.key("right", "right", "right", "down")
	h.wants("@@ app/Sources/Main/a.go")
	// The mouse: a click on a folder closes it, and one on a file shows it.
	h.send(tea.MouseClickMsg{X: 5, Y: 1, Button: tea.MouseLeft})
	same("● ▸ app/\n  ▾ docs/deep/er/\n    M x.md\n  M top.go")
	h.send(tea.MouseClickMsg{X: 5, Y: 3, Button: tea.MouseLeft})
	h.wants("@@ docs/deep/er/x.md")
	// A folder that's gone leaves the cursor on the file. The view is kept.
	h.key("up")
	h.d.diff.Files = h.d.diff.Files[4:]
	h.key("r")
	h.wants("@@ top.go")
	h.key("q", "d")
	if !h.m.folders {
		t.Error("the folders view isn't kept")
	}
	h.key("t")
	if h.m.folders {
		t.Error("t doesn't go back to the flat list")
	}
}

func TestChangesSayWhatTheyCompareWith(t *testing.T) {
	for base, want := range map[string]string{"": ", no commits yet", "HEAD": " since the last commit", "main": " since main"} {
		var d ipc.Diff
		d.Base = base
		if got := since(&d); got != want {
			t.Errorf("%q: %q", base, got)
		}
	}
	if got := whyEmpty(ipc.DiffFile{Status: ipc.FileReverted}); !strings.Contains(got, "undoes") {
		t.Error(got)
	}
}

func TestChangesCyclesWorktrees(t *testing.T) {
	h := changesHarness(t)
	h.d.diff.Root = "/w/main"
	h.d.diff.Worktrees = []ipc.DiffWorktree{
		{Path: "/w/main", Branch: "main", Current: true},
		{Path: "/w/feat", Branch: "feat-wt"},
	}
	h.key("r")
	h.key("w")
	if h.m.ch.worktree != "/w/feat" {
		t.Fatalf("after first w: worktree=%q, want /w/feat", h.m.ch.worktree)
	}
	h.d.diff.Root = "/w/feat"
	h.key("w")
	if h.m.ch.worktree != "" {
		t.Fatalf("after second w: worktree=%q, want empty (current)", h.m.ch.worktree)
	}
}
