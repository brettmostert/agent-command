// Package gitdiff reads what changed in a git repository since its branch left
// the default one: the changed files, and each one's diff, with what isn't
// committed yet marked.
//
// It only reads. Git takes no optional locks, runs no external diff or text
// conversion, and nothing in the repo or its index changes.
package gitdiff

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/brettmostert/agent-command/internal/worktree"
)

// File statuses.
const (
	Added      = "added"
	Modified   = "modified"
	Deleted    = "deleted"
	Renamed    = "renamed"
	Conflicted = "conflicted"
	// Reverted is a file that's as it was again: what isn't committed undoes
	// what the branch's commits did to it.
	Reverted = "reverted"
)

// Line kinds.
const (
	Context = "context"
	Add     = "add"
	Delete  = "delete"
	// Note is git's own remark, such as a missing newline at the file's end.
	Note = "note"
)

// Limits, so a diff fits in one message and a client can draw it.
const (
	MaxFiles     = 1000
	MaxLines     = 5000
	maxLineBytes = 2000
	// maxBytes is the most a file's hunks come to as JSON, with room for the
	// rest of the message (ipc.MaxLine).
	maxBytes = 1 << 20
	// maxCount is how much of the new files is read to count their lines.
	maxCount = 16 << 20
	// sniff is how much of a new file is checked for a zero byte, which makes
	// it binary, as git does.
	sniff = 8000
)

const gitTimeout = 20 * time.Second

// ErrNotRepo is why a folder has no diff.
var ErrNotRepo = errors.New("isn't in a git repository")

// ErrNoWorktree is returned when a requested worktree doesn't belong to the
// session's repository or no longer exists.
var ErrNoWorktree = errors.New("isn't a worktree of this repository")

// Worktree is a live git worktree of the session's repository.
type Worktree struct {
	Path string `json:"path"`
	// Branch is the branch checked out; "" when detached.
	Branch string `json:"branch,omitempty"`
	// Current is true for the worktree the session's own folder is in.
	Current bool `json:"current,omitempty"`
}

// Diff is what changed in a repo.
type Diff struct {
	// Root is the repo's folder: the files' paths are from it.
	Root string `json:"root"`
	// Branch is the branch checked out; "" for none.
	Branch string `json:"branch"`
	// Base names what it's compared with: the default branch, where this one
	// left it. "HEAD", the last commit, when there's no other branch to compare
	// with, and "" when the repo has no commit yet.
	Base string `json:"base"`
	// Worktrees lists live worktrees of the session's repo when there is more
	// than one, with the session's own worktree first.
	Worktrees []Worktree `json:"worktrees,omitempty"`
	// Files are the changed files, by path.
	Files []ChangedFile `json:"files"`
	// Truncated: there are more files than these.
	Truncated bool `json:"truncated,omitempty"`

	commit string // Base's commit, or the empty tree
	head   string // the last commit; "" for none
}

// ChangedFile is a changed file.
type ChangedFile struct {
	Path string `json:"path"`
	// OldPath is where a renamed file was.
	OldPath string `json:"old_path,omitempty"`
	Status  string `json:"status"`
	// Untracked: git doesn't have the file yet.
	Untracked bool `json:"untracked,omitempty"`
	// Uncommitted: some or all of its changes aren't committed.
	Uncommitted bool `json:"uncommitted,omitempty"`
	Added       int  `json:"added"`
	Removed     int  `json:"removed"`
	Binary      bool `json:"binary,omitempty"`
	// Hunks are its changes, when the file was asked for.
	Hunks []Hunk `json:"hunks,omitempty"`
	// Truncated: the file is too large, so its hunks or its counts stop short.
	Truncated bool `json:"truncated,omitempty"`
}

// Hunk is a block of changes, with the lines around them.
type Hunk struct {
	// Header is git's line for it: "@@ -1,4 +1,6 @@ func main() {".
	Header string     `json:"header"`
	Lines  []DiffLine `json:"lines"`
}

// DiffLine is one line of a hunk.
type DiffLine struct {
	Kind string `json:"kind"`
	// Old and New are its numbers in the file before and after; 0 for a line
	// that isn't there.
	Old  int    `json:"old,omitempty"`
	New  int    `json:"new,omitempty"`
	Text string `json:"text"`
	// Uncommitted: the line is added or removed, and that isn't committed.
	Uncommitted bool `json:"uncommitted,omitempty"`
}

// Files lists what changed in the repo dir is in.
func Files(ctx context.Context, dir string) (*Diff, error) {
	return FilesAt(ctx, dir, "")
}

// FilesAt lists what changed in dir's repo, or in wt when set (which must be a
// live worktree of dir's repository).
func FilesAt(ctx context.Context, dir, wt string) (*Diff, error) {
	ctx, cancel := context.WithTimeout(ctx, gitTimeout)
	defer cancel()
	d, err := list(ctx, dir, wt)
	if err != nil {
		return nil, err
	}
	d.countNew()
	return d, nil
}

// One is the diff with only the file at path, its hunks included. It has no
// files when that one hasn't changed.
func One(ctx context.Context, dir, path string) (*Diff, error) {
	return OneAt(ctx, dir, "", path)
}

// OneAt is One, targeting wt when set (a live worktree of dir's repository).
func OneAt(ctx context.Context, dir, wt, path string) (*Diff, error) {
	ctx, cancel := context.WithTimeout(ctx, gitTimeout)
	defer cancel()
	d, err := list(ctx, dir, wt)
	if err != nil {
		return nil, err
	}
	i := slices.IndexFunc(d.Files, func(f ChangedFile) bool { return valid(f.Path) == path })
	d.Truncated = false
	if i < 0 {
		d.Files = []ChangedFile{}
		return d, nil
	}
	f := d.Files[i]
	switch {
	case f.Untracked:
		d.readNew(&f)
	case f.Status != Reverted:
		if err := d.readHunks(ctx, &f); err != nil {
			return nil, err
		}
	}
	if err := d.markLines(ctx, &f); err != nil {
		return nil, err
	}
	d.Files = []ChangedFile{f}
	return d, nil
}

// Clean makes the paths safe to send as JSON, where text is UTF-8.
func (d *Diff) Clean() {
	d.Root = valid(d.Root)
	for i := range d.Worktrees {
		d.Worktrees[i].Path = valid(d.Worktrees[i].Path)
		d.Worktrees[i].Branch = valid(d.Worktrees[i].Branch)
	}
	for i := range d.Files {
		d.Files[i].Path, d.Files[i].OldPath = valid(d.Files[i].Path), valid(d.Files[i].OldPath)
	}
}

func list(ctx context.Context, dir, wantWorktree string) (*Diff, error) {
	if _, err := os.Stat(dir); err != nil {
		return nil, fmt.Errorf("%s isn't there any more", dir)
	}
	if _, err := exec.LookPath("git"); err != nil {
		return nil, errors.New("git isn't installed")
	}
	ownRoot, err := git(ctx, dir, "rev-parse", "--show-toplevel")
	if err != nil {
		if ctx.Err() != nil {
			return nil, ctx.Err()
		}
		return nil, fmt.Errorf("%s %w", dir, ErrNotRepo)
	}
	ownRoot = filepath.FromSlash(ownRoot)
	wts := readWorktrees(ctx, ownRoot)
	root := ownRoot
	if wantWorktree != "" {
		found := false
		for _, w := range wts {
			if samePath(w.Path, wantWorktree) {
				root = w.Path
				found = true
				break
			}
		}
		if !found {
			return nil, fmt.Errorf("%s %w", wantWorktree, ErrNoWorktree)
		}
	}
	d := &Diff{Root: root, Files: []ChangedFile{}}
	if len(wts) > 1 {
		d.Worktrees = wts
	}
	if b, err := git(ctx, root, "symbolic-ref", "--quiet", "--short", "HEAD"); err == nil {
		d.Branch = b
	}
	if err := d.findBase(ctx); err != nil {
		return nil, err
	}
	out, err := git(ctx, root, slices.Concat(diffArgs, []string{"--raw", "--numstat", "-z", d.commit, "--"})...)
	if err != nil {
		return nil, err
	}
	d.Files = parseFiles(out)
	// Compared with a commit, a file in a merge conflict is only modified.
	out, err = git(ctx, root, "ls-files", "--unmerged", "-z") // 100644 abc 2, tab, path
	if err != nil {
		return nil, err
	}
	conflicts := map[string]bool{}
	for e := range strings.SplitSeq(out, "\x00") {
		_, path, _ := strings.Cut(e, "\t")
		conflicts[path] = true
	}
	at := map[string]int{}
	for i, f := range d.Files {
		at[f.Path] = i
		if conflicts[f.Path] {
			d.Files[i].Status = Conflicted
		}
	}
	out, err = git(ctx, root, "ls-files", "--others", "--exclude-standard", "-z")
	if err != nil {
		return nil, err
	}
	for p := range strings.SplitSeq(out, "\x00") {
		if p == "" || strings.HasSuffix(p, "/") { // a folder is another repo inside this one
			continue
		}
		f := ChangedFile{Path: p, Status: Added, Untracked: true, Uncommitted: true}
		if i, ok := at[p]; ok {
			d.Files[i] = f // deleted in git, and there again
		} else {
			d.Files = append(d.Files, f)
		}
	}
	if err := d.markFiles(ctx); err != nil {
		return nil, err
	}
	slices.SortFunc(d.Files, func(a, b ChangedFile) int { return strings.Compare(a.Path, b.Path) })
	return d, nil
}

// markFiles marks the files with changes that aren't committed, and adds the
// ones those changes put back as they were.
func (d *Diff) markFiles(ctx context.Context) error {
	if d.commit == d.head || d.head == "" {
		for i := range d.Files {
			d.Files[i].Uncommitted = true
		}
		return nil
	}
	// Without renames, so both of a renamed file's paths are here.
	out, err := git(ctx, d.Root, "diff", "--no-ext-diff", "--no-relative", "--no-renames", "--name-only", "-z", d.head, "--")
	if err != nil {
		return err
	}
	changed := map[string]bool{}
	for p := range strings.SplitSeq(out, "\x00") {
		if p != "" {
			changed[p] = true
		}
	}
	listed := map[string]bool{}
	for i := range d.Files {
		f := &d.Files[i]
		listed[f.Path], listed[f.OldPath] = true, true
		f.Uncommitted = f.Untracked || changed[f.Path] || changed[f.OldPath]
	}
	for p := range changed {
		if !listed[p] {
			d.Files = append(d.Files, ChangedFile{Path: p, Status: Reverted, Uncommitted: true})
		}
	}
	return nil
}

// markLines marks f's added and removed lines that aren't committed.
func (d *Diff) markLines(ctx context.Context, f *ChangedFile) error {
	if !f.Uncommitted || len(f.Hunks) == 0 {
		return nil
	}
	mark := func(DiffLine) bool { return true }
	if !f.Untracked && d.commit != d.head && d.head != "" {
		// An added line isn't committed when it's added since the last commit; a
		// removed one, unless a commit has removed it.
		_, added, err := d.changedLines(ctx, f, d.head)
		if err != nil {
			return err
		}
		removed, _, err := d.changedLines(ctx, f, d.commit, d.head)
		if err != nil {
			return err
		}
		mark = func(l DiffLine) bool {
			return l.Kind == Add && added.has(l.New) || l.Kind == Delete && !removed.has(l.Old)
		}
	}
	for _, h := range f.Hunks {
		for i := range h.Lines {
			if k := h.Lines[i].Kind; k == Add || k == Delete {
				h.Lines[i].Uncommitted = mark(h.Lines[i])
			}
		}
	}
	return nil
}

// spans are ranges of line numbers, each its first and the one after its last.
type spans [][2]int

func (s spans) has(n int) bool {
	return slices.ContainsFunc(s, func(x [2]int) bool { return n >= x[0] && n < x[1] })
}

// changedLines are the numbers of the lines f lost and got between two
// commits, or since one: as they were, and as they are.
func (d *Diff) changedLines(ctx context.Context, f *ChangedFile, commits ...string) (removed, added spans, err error) {
	args := slices.Concat(diffArgs, []string{"--patch", "--unified=0"}, commits, []string{"--", f.Path})
	if f.OldPath != "" {
		args = append(args, f.OldPath)
	}
	err = stream(ctx, d.Root, args, func(r *bufio.Reader) bool {
		for {
			text, err := readLine(r)
			if err != nil {
				return true
			}
			// With no lines around them, only a header starts with "@@".
			if o, ol, n, nl, ok := parseHeader(text); ok {
				removed, added = append(removed, [2]int{o, o + ol}), append(added, [2]int{n, n + nl})
			}
		}
	})
	return removed, added, err
}

// findBase finds what to compare with.
func (d *Diff) findBase(ctx context.Context) error {
	head, err := git(ctx, d.Root, "rev-parse", "--verify", "--quiet", "HEAD^{commit}")
	if err != nil { // no commit yet: every file is new
		d.commit, err = git(ctx, d.Root, "hash-object", "-t", "tree", "--stdin")
		return err
	}
	d.Base, d.commit, d.head = "HEAD", head, head
	// The default branch, on origin and here. Origin's may be behind this
	// clone's, so the one the branch left last is taken.
	var names []string
	if b, err := git(ctx, d.Root, "symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"); err == nil {
		names = append(names, strings.TrimPrefix(b, "origin/"))
	}
	best := -1
	for _, name := range append(names, "main", "master") {
		for _, ref := range []string{"refs/remotes/origin/" + name, "refs/heads/" + name} {
			if ref == "refs/heads/"+d.Branch {
				continue // the branch itself
			}
			from, err := git(ctx, d.Root, "merge-base", ref, head)
			if err != nil {
				continue
			}
			count, err := git(ctx, d.Root, "rev-list", "--count", from+".."+head)
			if err != nil {
				return err
			}
			if n, err := strconv.Atoi(count); err == nil && (best < 0 || n < best) {
				best, d.commit = n, from
				d.Base = strings.TrimPrefix(strings.TrimPrefix(ref, "refs/remotes/"), "refs/heads/")
			}
		}
		if best >= 0 {
			return nil
		}
	}
	return nil
}

// diffArgs run git diff the same whatever the person's own git settings say.
var diffArgs = []string{"diff", "--no-ext-diff", "--no-textconv", "--no-color", "--no-relative", "--find-renames"}

// parseFiles reads `git diff --raw --numstat -z`: every file's status, then
// every file's counts.
func parseFiles(out string) []ChangedFile {
	files := []ChangedFile{}
	at := map[string]int{}
	t := strings.Split(out, "\x00")
	for i := 0; i < len(t); i++ {
		if strings.HasPrefix(t[i], ":") { // :100644 100644 abc def M, path (, new path)
			f := ChangedFile{Status: Modified}
			kind := t[i][strings.LastIndexByte(t[i], ' ')+1:]
			switch kind[:min(1, len(kind))] {
			case "A":
				f.Status = Added
			case "D":
				f.Status = Deleted
			case "R", "C":
				f.Status = Renamed
				i++
				if i < len(t) {
					f.OldPath = t[i]
				}
			}
			if i++; i >= len(t) {
				break
			}
			f.Path = t[i]
			if _, ok := at[f.Path]; ok {
				continue // a merge conflict can list it twice
			}
			at[f.Path] = len(files)
			files = append(files, f)
			continue
		}
		n := strings.SplitN(t[i], "\t", 3) // added, removed, path ("" for a rename: old path, new path)
		if len(n) < 3 {
			continue
		}
		path := n[2]
		if path == "" {
			if i += 2; i >= len(t) {
				break
			}
			path = t[i]
		}
		j, ok := at[path]
		if !ok {
			continue
		}
		f := &files[j]
		f.Binary = n[0] == "-"
		if a, err := strconv.Atoi(n[0]); err == nil {
			f.Added = max(f.Added, a)
		}
		if r, err := strconv.Atoi(n[1]); err == nil {
			f.Removed = max(f.Removed, r)
		}
	}
	return files
}

// readHunks reads a tracked file's hunks.
func (d *Diff) readHunks(ctx context.Context, f *ChangedFile) error {
	args := slices.Concat(diffArgs, []string{"--patch", "--unified=3", d.commit, "--", f.Path})
	if f.OldPath != "" {
		args = append(args, f.OldPath)
	}
	return stream(ctx, d.Root, args, func(r *bufio.Reader) bool {
		f.Hunks, f.Truncated = parseHunks(r)
		return !f.Truncated
	})
}

// stream runs git and reads its output as it comes, so a large one isn't all
// in memory. read says whether it read to the end: git is stopped if not.
func stream(ctx context.Context, dir string, args []string, read func(*bufio.Reader) bool) error {
	ctx, cancel := context.WithCancel(ctx)
	defer cancel()
	c := command(ctx, dir, args...)
	var stderr bytes.Buffer
	c.Stderr = &stderr
	out, err := c.StdoutPipe()
	if err != nil {
		return err
	}
	if err := c.Start(); err != nil {
		return err
	}
	if !read(bufio.NewReaderSize(out, 64<<10)) {
		cancel() // the rest isn't wanted
		_ = c.Wait()
		return nil
	}
	if err := c.Wait(); err != nil {
		return fmt.Errorf("git %s: %s", args[0], firstOf(strings.TrimSpace(stderr.String()), err.Error()))
	}
	return nil
}

// parseHunks reads a patch of one file, and says whether it stopped short.
func parseHunks(br *bufio.Reader) ([]Hunk, bool) {
	var b builder
	var oldLeft, newLeft int
	for {
		text, err := readLine(br)
		if err != nil {
			return b.hunks, false
		}
		// Inside a hunk its header's counts say what's left, so a removed line
		// "-- x" isn't taken for a header.
		if oldLeft <= 0 && newLeft <= 0 {
			if strings.HasPrefix(text, `\`) && len(b.hunks) > 0 {
				b.add(Note, strings.TrimPrefix(text, `\ `))
			} else if o, ol, n, nl, ok := parseHeader(text); ok {
				oldLeft, newLeft = ol, nl
				b.start(text, o, n)
			}
			continue
		}
		kind := Context
		if text != "" {
			switch text[0] {
			case '+':
				kind = Add
			case '-':
				kind = Delete
			case '\\':
				b.add(Note, strings.TrimPrefix(text, `\ `))
				continue
			}
			text = text[1:]
		}
		if !b.add(kind, text) {
			return b.hunks, true
		}
		if kind != Add {
			oldLeft--
		}
		if kind != Delete {
			newLeft--
		}
	}
}

// parseHeader reads "@@ -1,4 +1,6 @@": where the hunk starts in the old and
// the new file, and how many lines of each it has.
func parseHeader(s string) (o, ol, n, nl int, ok bool) {
	p := strings.SplitN(s, " ", 4)
	if len(p) < 4 || p[0] != "@@" || !strings.HasPrefix(p[1], "-") || !strings.HasPrefix(p[2], "+") {
		return 0, 0, 0, 0, false
	}
	o, ol, ok1 := parseRange(p[1][1:])
	n, nl, ok2 := parseRange(p[2][1:])
	return o, ol, n, nl, ok1 && ok2
}

func parseRange(s string) (start, count int, ok bool) {
	a, b, many := strings.Cut(s, ",")
	start, err := strconv.Atoi(a)
	if err != nil {
		return 0, 0, false
	}
	if !many {
		return start, 1, true
	}
	count, err = strconv.Atoi(b)
	return start, count, err == nil
}

// builder gathers hunks up to the limits.
type builder struct {
	hunks       []Hunk
	old, new    int
	lines, size int
}

func (b *builder) start(header string, oldAt, newAt int) {
	b.hunks = append(b.hunks, Hunk{Header: valid(header), Lines: []DiffLine{}})
	b.old, b.new = oldAt, newAt
}

// add adds a line to the last hunk, and says whether there was room.
func (b *builder) add(kind, text string) bool {
	l := DiffLine{Kind: kind, Text: valid(text)}
	if kind == Context || kind == Delete {
		l.Old = b.old
		b.old++
	}
	if kind == Context || kind == Add {
		l.New = b.new
		b.new++
	}
	j, err := json.Marshal(l)
	if err != nil || b.lines >= MaxLines || b.size+len(j) > maxBytes {
		return false
	}
	b.lines++
	b.size += len(j) + 1
	h := &b.hunks[len(b.hunks)-1]
	h.Lines = append(h.Lines, l)
	return true
}

// readLine reads a line without its newline, cutting a very long one short.
// It's io.EOF after the last one.
func readLine(r *bufio.Reader) (string, error) {
	var line []byte
	cut := false
	for {
		part, err := r.ReadSlice('\n')
		if err != nil && len(part) == 0 && len(line) == 0 {
			return "", err
		}
		part = bytes.TrimSuffix(part, []byte{'\n'})
		if room := maxLineBytes - len(line); len(part) > room {
			part, cut = part[:room], true
		}
		line = append(line, part...)
		if errors.Is(err, bufio.ErrBufferFull) {
			continue
		}
		if cut {
			return string(line) + "…", nil
		}
		return string(line), nil
	}
}

// countNew counts the new files' lines, and cuts the list at MaxFiles.
func (d *Diff) countNew() {
	if len(d.Files) > MaxFiles {
		d.Files, d.Truncated = d.Files[:MaxFiles], true
	}
	left := int64(maxCount)
	for i := range d.Files {
		f := &d.Files[i]
		if !f.Untracked {
			continue
		}
		r, size, err := d.open(f.Path)
		if err != nil {
			continue // gone since, or not one to read
		}
		if size > left {
			f.Truncated = true
		} else {
			left -= size
			f.Added, f.Binary = count(r)
		}
		_ = r.Close()
	}
}

// count counts r's lines, and says whether it's binary.
func count(r io.Reader) (lines int, binary bool) {
	buf := make([]byte, 64<<10)
	whole := true // the last line read has its newline
	for first := true; ; {
		n, err := r.Read(buf)
		if n > 0 {
			if first && bytes.IndexByte(buf[:min(n, sniff)], 0) >= 0 {
				return 0, true
			}
			first = false
			lines += bytes.Count(buf[:n], []byte{'\n'})
			whole = bytes.HasSuffix(buf[:n], []byte{'\n'})
		}
		if err != nil {
			break
		}
	}
	if !whole {
		lines++
	}
	return lines, false
}

// readNew reads a file git doesn't have yet as one hunk of added lines.
func (d *Diff) readNew(f *ChangedFile) {
	r, _, err := d.open(f.Path)
	if err != nil {
		return
	}
	defer func() { _ = r.Close() }()
	br := bufio.NewReaderSize(r, 64<<10)
	head, _ := br.Peek(sniff)
	if bytes.IndexByte(head, 0) >= 0 {
		f.Binary = true
		return
	}
	var b builder
	b.start("", 0, 1)
	for {
		text, err := readLine(br)
		if err != nil {
			break
		}
		if !b.add(Add, text) {
			f.Truncated = true
			break
		}
	}
	f.Added = b.lines
	if b.lines > 0 {
		b.hunks[0].Header = fmt.Sprintf("@@ -0,0 +1,%d @@", b.lines)
		f.Hunks = b.hunks
	}
}

// open opens a new file to read. A link is its target's path, as git keeps
// it: what it points at isn't in the repo's changes.
func (d *Diff) open(path string) (io.ReadCloser, int64, error) {
	root, err := os.OpenRoot(d.Root)
	if err != nil {
		return nil, 0, err
	}
	defer func() { _ = root.Close() }()
	name := filepath.FromSlash(path)
	info, err := root.Lstat(name)
	if err != nil {
		return nil, 0, err
	}
	if info.Mode()&os.ModeSymlink != 0 {
		to, err := root.Readlink(name)
		return io.NopCloser(strings.NewReader(to)), int64(len(to)), err
	}
	if !info.Mode().IsRegular() {
		return nil, 0, errors.New("not a file")
	}
	f, err := root.Open(name)
	return f, info.Size(), err
}

// command is git in dir, only reading: no locks, no monitor to start, and
// paths as they are.
func command(ctx context.Context, dir string, args ...string) *exec.Cmd {
	c := exec.CommandContext(ctx, "git", append([]string{"-C", dir, "--no-optional-locks", "--literal-pathspecs", // #nosec G204 -- fixed git subcommands, no shell
		"-c", "core.fsmonitor=false", "-c", "core.quotePath=false", "-c", "diff.suppressBlankEmpty=false"}, args...)...)
	c.Env = append(worktree.WithoutGitVars(os.Environ()), "LC_ALL=C")
	return c
}

// git runs git and returns its output, without the newline at its end.
func git(ctx context.Context, dir string, args ...string) (string, error) {
	c := command(ctx, dir, args...)
	var stderr bytes.Buffer
	c.Stderr = &stderr
	out, err := c.Output()
	if err != nil {
		if ctx.Err() != nil {
			return "", fmt.Errorf("git %s took too long", args[0])
		}
		return "", fmt.Errorf("git %s: %s", args[0], firstOf(strings.TrimSpace(stderr.String()), err.Error()))
	}
	return strings.TrimSuffix(string(out), "\n"), nil
}

// readWorktrees lists live (non-bare, non-prunable) worktrees of ownRoot's
// repository, putting ownRoot first with Current set.
func readWorktrees(ctx context.Context, ownRoot string) []Worktree {
	out, err := git(ctx, ownRoot, "worktree", "list", "--porcelain")
	if err != nil {
		return []Worktree{{Path: ownRoot, Current: true}}
	}
	return parseWorktrees(out, ownRoot)
}

func parseWorktrees(out, ownRoot string) []Worktree {
	var all []Worktree
	var cur Worktree
	var skip, have bool
	flush := func() {
		if !have {
			return
		}
		if !skip && cur.Path != "" {
			if _, err := os.Stat(cur.Path); err == nil {
				cur.Current = samePath(cur.Path, ownRoot)
				all = append(all, cur)
			}
		}
		cur, skip, have = Worktree{}, false, false
	}
	for line := range strings.SplitSeq(out, "\n") {
		line = strings.TrimSuffix(line, "\r")
		if line == "" {
			flush()
			continue
		}
		have = true
		switch {
		case strings.HasPrefix(line, "worktree "):
			cur.Path = filepath.FromSlash(strings.TrimPrefix(line, "worktree "))
		case strings.HasPrefix(line, "branch "):
			ref := strings.TrimPrefix(line, "branch ")
			cur.Branch = strings.TrimPrefix(ref, "refs/heads/")
		case line == "bare" || line == "prunable" || strings.HasPrefix(line, "prunable "):
			skip = true
		}
	}
	flush()
	if i := slices.IndexFunc(all, func(w Worktree) bool { return w.Current }); i > 0 {
		mine := all[i]
		copy(all[1:i+1], all[:i])
		all[0] = mine
	}
	return all
}

func samePath(a, b string) bool {
	return canonicalPath(a) == canonicalPath(b)
}

func canonicalPath(p string) string {
	if r, err := filepath.EvalSymlinks(p); err == nil {
		return filepath.Clean(r)
	}
	return filepath.Clean(p)
}

func firstOf(a, b string) string {
	if a != "" {
		return a
	}
	return b
}

func valid(s string) string { return strings.ToValidUTF8(s, "�") }
