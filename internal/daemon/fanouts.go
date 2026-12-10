package daemon

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/harness"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/store"
	"github.com/brettmostert/agent-command/internal/worktree"
)

// Fan-outs: a fan-out is a group that runs one prompt in several harnesses,
// one session each. Only running its prompt in another harness adds a
// session to it. A session moved out leaves it for good, and a fan-out
// holds no groups and has no path.

// errFanOut is why nothing moves into a fan-out.
func errFanOut(g *core.Group) error {
	return invalid("%q is a fan-out: only running its prompt in another harness adds a session to it", g.Name)
}

// fanOutOf is group id when it's a fan-out, else nil.
func fanOutOf(ctx context.Context, st *store.Store, id string) *core.Group {
	if id == "" {
		return nil
	}
	g, err := st.Group(ctx, id)
	if err != nil || !g.IsFanOut() {
		return nil
	}
	return g
}

// refuseFanOut refuses what can't be done to a fan-out, saying why.
func refuseFanOut(ctx context.Context, st *store.Store, id, what string) error {
	if g := fanOutOf(ctx, st, id); g != nil {
		return invalid("%q is a fan-out: %s", g.Name, what)
	}
	return nil
}

// pruneFanOuts drops each fan-out's runs whose session isn't in it any more:
// moved out, or deleted. It's run after anything that moves sessions.
func pruneFanOuts(ctx context.Context, st *store.Store) error {
	groups, err := st.Groups(ctx, true)
	if err != nil {
		return err
	}
	for _, g := range groups {
		if err := pruneFanOut(ctx, st, g); err != nil {
			return err
		}
	}
	return nil
}

// pruneFanOut drops fan-out g's runs whose session isn't in it any more. Any
// other group is left as it is.
func pruneFanOut(ctx context.Context, st *store.Store, g *core.Group) error {
	if !g.IsFanOut() || len(g.FanOut.Runs) == 0 {
		return nil
	}
	f := *g.FanOut
	f.Runs = slices.DeleteFunc(slices.Clone(f.Runs), func(r core.FanOutRun) bool {
		s, err := st.Session(ctx, r.SessionID)
		return err != nil || s.GroupID != g.ID
	})
	if len(f.Runs) == len(g.FanOut.Runs) {
		return nil
	}
	return st.SetFanOut(ctx, g.ID, f)
}

// pruneGroup prunes group id, a deleted session's, if it's a fan-out.
func pruneGroup(ctx context.Context, st *store.Store, id string) error {
	if g := fanOutOf(ctx, st, id); g != nil {
		return pruneFanOut(ctx, st, g)
	}
	return nil
}

// fanOutNew makes a fan-out and starts a session in it for each run.
func (d *Daemon) fanOutNew(ctx context.Context, req ipc.FanOutNewRequest) (*ipc.FanOutResult, error) {
	if d.cfg.Hosts == nil {
		return nil, errors.New("sessions can't start here: run `acmd doctor`")
	}
	req.Prompt = strings.TrimSpace(req.Prompt)
	if req.Prompt == "" {
		return nil, badRequest("a fan-out needs a prompt")
	}
	if len(req.Sessions) > 0 {
		return d.fanOutFrom(ctx, req)
	}
	if err := checkRuns(req.Runs); err != nil {
		return nil, err
	}
	d.mu.Lock()
	err := func() error {
		if req.GroupID == "" {
			if req.WorkspaceID != "" {
				_, err := liveWorkspace(ctx, d.store, req.WorkspaceID)
				return err
			}
			return nil
		}
		return checkParent(ctx, d.store, req.GroupID)
	}()
	d.mu.Unlock()
	if err != nil {
		return nil, err
	}
	dir := req.Dir
	if dir == "" {
		dir = cmp.Or(d.folderPath(ctx, req.GroupID), d.workspacePath(ctx, d.workspaceOfGroup(ctx, req.GroupID, req.WorkspaceID)))
	}
	if dir == "" {
		return nil, badRequest("no folder for the fan-out: give it one")
	}
	if info, err := os.Stat(dir); err != nil || !info.IsDir() {
		return nil, badRequest("the folder %s isn't there", dir)
	}
	inRepo := inGitRepo(ctx, dir) == nil
	wt := inRepo
	if req.Worktree != nil {
		if *req.Worktree && !inRepo {
			return nil, badRequest("%s isn't in a git repository, so its sessions can't have worktrees", dir)
		}
		wt = *req.Worktree
	}
	folder := strings.TrimSpace(req.WorktreeFolder)
	if folder == worktree.State {
		folder = filepath.Join(d.cfg.Paths.StateDir, "worktrees")
	}
	if err := checkWorktreeFolder(folder); err != nil {
		return nil, err
	}
	if !wt {
		folder = ""
	}
	name := cmp.Or(strings.TrimSpace(req.Name), fanOutName(req.Prompt))
	d.mu.Lock()
	g, err := d.createFanOut(ctx, name, req.WorkspaceID, req.GroupID, core.FanOut{Prompt: req.Prompt, Dir: dir, Worktree: wt, WorktreeFolder: folder})
	d.mu.Unlock()
	if err != nil {
		return nil, err
	}
	out := d.startRuns(ctx, g, req.Runs)
	if len(out.Sessions) == 0 { // nothing started: no fan-out either
		d.mu.Lock()
		_ = d.store.DeleteGroup(ctx, g.ID)
		d.mu.Unlock()
		return nil, fmt.Errorf("no session started: %s", out.Failed[0].Error)
	}
	return out, nil
}

// fanOutAdd runs fan-out id's prompt in more harnesses.
func (d *Daemon) fanOutAdd(ctx context.Context, req ipc.FanOutAddRequest) (*ipc.FanOutResult, error) {
	if d.cfg.Hosts == nil {
		return nil, errors.New("sessions can't start here: run `acmd doctor`")
	}
	if err := checkRuns(req.Runs); err != nil {
		return nil, err
	}
	d.mu.Lock()
	g, err := d.store.Group(ctx, req.GroupID)
	d.mu.Unlock()
	switch {
	case err != nil:
		return nil, err
	case !g.IsFanOut():
		return nil, invalid("%q isn't a fan-out", g.Name)
	case !g.ArchivedAt.IsZero():
		return nil, invalid("%q is archived: unarchive it first", g.Name)
	}
	out := d.startRuns(ctx, g, req.Runs)
	if len(out.Sessions) == 0 {
		return nil, fmt.Errorf("no session started: %s", out.Failed[0].Error)
	}
	return out, nil
}

// checkWorktreeFolder says whether folder is somewhere worktrees can go:
// "" (the setting's), beside or inside the repo, or a whole path.
func checkWorktreeFolder(folder string) error {
	switch {
	case folder == "", folder == worktree.Beside, folder == worktree.Inside,
		filepath.IsAbs(folder), folder == "~", strings.HasPrefix(folder, "~/"):
		return nil
	}
	return badRequest("worktrees go in a whole path, %q or %q, not %q", worktree.Beside, worktree.Inside, folder)
}

// checkRuns says whether runs can be a fan-out's: at least one, each an
// agent's harness.
func checkRuns(runs []ipc.FanOutRun) error {
	if len(runs) == 0 {
		return badRequest("a fan-out needs a harness to run its prompt in")
	}
	for _, r := range runs {
		if r.HarnessKind == core.HarnessTerminal {
			return badRequest("a fan-out runs its prompt in an agent, not a terminal")
		}
	}
	return nil
}

// createFanOut makes a fan-out named name, or name and the next number
// when that's taken (d.mu is held).
func (d *Daemon) createFanOut(ctx context.Context, name, ws, parent string, f core.FanOut) (*core.Group, error) {
	for n := 1; ; n++ {
		try := name
		if n > 1 {
			try = fmt.Sprintf("%s %d", name, n)
		}
		g, err := d.store.CreateFanOut(ctx, try, "", ws, parent, f)
		if !errors.Is(err, store.ErrDuplicateName) || n >= 100 {
			return g, err
		}
	}
}

// startRuns starts a session in fan-out g for each run, all at once, and
// adds each one's run to it. One that can't start is said in Failed. The
// results are in the order of runs.
func (d *Daemon) startRuns(ctx context.Context, g *core.Group, runs []ipc.FanOutRun) *ipc.FanOutResult {
	f := *g.FanOut
	d.mu.Lock()
	taken := map[string]bool{}
	if all, err := d.store.Sessions(ctx, false); err == nil {
		for _, s := range all {
			if s.GroupID == g.ID {
				taken[strings.ToLower(s.Name)] = true
			}
		}
	}
	d.mu.Unlock()
	type result struct {
		run     core.FanOutRun
		session *core.Session
		failed  *ipc.FanOutFailure
	}
	results := make([]result, len(runs))
	var wg sync.WaitGroup
	for i, r := range runs {
		h, err := d.newHarness(ctx, r.HarnessID, r.HarnessKind)
		if err == nil && h == nil {
			err = badRequest("a fan-out runs its prompt in an agent, not a terminal")
		}
		if err != nil {
			results[i].failed = &ipc.FanOutFailure{Harness: cmp.Or(r.HarnessID, core.KindTitle(r.HarnessKind)), Error: err.Error()}
			continue
		}
		name := uniqueName(runName(g.Name, h.Name, r.Settings), taken)
		taken[strings.ToLower(name)] = true
		wg.Go(func() { // checking its flags runs its program: each on its own
			settings, err := d.checkRunSettings(*h, r.Settings)
			if err != nil {
				results[i].failed = &ipc.FanOutFailure{Harness: h.Name, Error: err.Error()}
				return
			}
			nr := ipc.NewRequest{Cwd: f.Dir, HarnessID: h.ID, Name: name, Prompt: f.Prompt, GroupID: g.ID, FanOut: g.ID, Settings: settings}
			if f.Worktree {
				nr.Worktree, nr.Branch, nr.WorktreeFolder = true, name, f.WorktreeFolder
			}
			results[i].run = core.FanOutRun{HarnessID: h.ID, HarnessKind: h.Kind, Settings: settings}
			s, err := d.newSession(ctx, nr)
			if err != nil {
				results[i].failed = &ipc.FanOutFailure{Harness: h.Name, Error: err.Error()}
				return
			}
			results[i].session = s
			results[i].run.SessionID = s.ID
		})
	}
	wg.Wait()
	out := &ipc.FanOutResult{}
	var started []core.FanOutRun
	for _, r := range results {
		if r.failed != nil {
			out.Failed = append(out.Failed, *r.failed)
			continue
		}
		started = append(started, r.run)
		out.Sessions = append(out.Sessions, ipc.SessionOf(r.session))
	}
	d.mu.Lock()
	defer d.mu.Unlock()
	if len(started) > 0 {
		// As it is now: a run may have left it, or another add joined it.
		if now, err := d.store.Group(ctx, g.ID); err == nil && now.FanOut != nil {
			f = *now.FanOut
		}
		f.Runs = append(f.Runs, started...)
		if err := d.store.SetFanOut(ctx, g.ID, f); err != nil {
			d.cfg.Log.Printf("fan-out %s: keeping its runs: %v", g.ID, err)
		}
		g.FanOut = &f
	}
	out.Group = ipc.GroupOf(g)
	return out
}

// checkRunSettings checks a run's settings for harness h, as a job's are,
// and gives them tidied.
func (d *Daemon) checkRunSettings(h core.Harness, values map[string][]string) (map[string][]string, error) {
	settings := harness.SettingsFor(h.Kind)
	if err := harness.CheckSettings(settings, values); err != nil {
		return nil, err
	}
	if msg := d.checkHarnessFlags(h, settings, values); msg != "" {
		return nil, errors.New(msg)
	}
	return harness.Tidy(values), nil
}

// fanOutName is a fan-out's name from its prompt: its first line, without
// Markdown's heading marks, at most 40 characters, cut at a word.
func fanOutName(prompt string) string {
	line, _, _ := strings.Cut(strings.TrimSpace(prompt), "\n")
	line = strings.TrimSpace(strings.TrimLeft(strings.TrimSpace(line), "#>*- "))
	if r := []rune(line); len(r) > 40 {
		cut := string(r[:40])
		if i := strings.LastIndex(cut, " "); i > 20 {
			cut = cut[:i]
		}
		line = strings.TrimSpace(cut) + "…"
	}
	return cmp.Or(line, "Fan-out")
}

// runName is a fan-out session's name: the fan-out's, its harness's, and its
// model when it has one: "fix login - Claude (opus)".
func runName(fanOut, harness string, settings map[string][]string) string {
	name := fanOut + " - " + harness
	if m := settings["model"]; len(m) > 0 && m[0] != "" {
		name += " (" + m[0] + ")"
	}
	return name
}

// uniqueName is name, or name and the next number when taken has it
// (lower case): "fix login - Claude - 2".
func uniqueName(name string, taken map[string]bool) string {
	if !taken[strings.ToLower(name)] {
		return name
	}
	for n := 2; ; n++ {
		if try := fmt.Sprintf("%s - %d", name, n); !taken[strings.ToLower(try)] {
			return try
		}
	}
}
