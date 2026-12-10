package cli

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"github.com/spf13/cobra"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/setup"
	"github.com/brettmostert/agent-command/internal/worktree"
)

// newFanOutCmd is `acmd fanout`: one prompt run in several harnesses, a
// session each, grouped as a fan-out to compare.
func newFanOutCmd() *cobra.Command {
	cmd := &cobra.Command{
		Use:   "fanout",
		Short: "Run one prompt in several harnesses, a session each, to compare them",
		Long: "A fan-out is a group that runs one prompt in several harnesses, a session each, from one folder.\n" +
			"Each session gets its own git worktree when the folder is in a repo (--no-worktree turns it off).\n" +
			"Only running its prompt in another harness (acmd fanout add) adds a session to it.\n\n" +
			"Each --run is a harness, by name or a kind (claude, antigravity) for its default, with settings\n" +
			"in place of the harness's after a colon: --run claude:model=opus,effort=high. Repeat a key for a\n" +
			"list (add-dir=a,add-dir=b). See acmd harness settings. A harness can run more than once.",
	}
	cmd.AddCommand(newFanOutNewCmd(), newFanOutAddCmd())
	return cmd
}

func newFanOutNewCmd() *cobra.Command {
	var (
		runs, sessions      []string
		dir, group, ws, nm  string
		on, wtFolder        string
		prompt              string
		noWorktree, worktre bool
	)
	cmd := &cobra.Command{
		Use:   "new (--run <harness[:key=value,…]> --run … | --session <id> --session …) [--dir <folder>] [--no-worktree] [-- <prompt>]",
		Short: "Make a fan-out: start the prompt in each --run's harness, or send it to each --session",
		Long: "Make a fan-out: start the prompt in each --run's harness, a new session each, or send it to\n" +
			"sessions that are there already, by --session id (acmd find gives ids). Each one moves into the\n" +
			"fan-out, in its own folder, and is sent the prompt: typed in when it's done, or as it resumes\n" +
			"when it's stopped. One that can't take a prompt now (busy, waiting for you, a terminal) is left\n" +
			"out, and says why. It needs two that can. The fan-out goes in the first one's group.",
		Example: `  acmd fanout new --run claude:model=opus --run claude:model=sonnet --run antigravity -- Fix the login bug
  acmd fanout new --run claude --run agy --dir ~/shop --no-worktree --prompt "Review the README"
  acmd fanout new --session 01M9D8779TV7M41HBWKTHXME4T --session 01M9D877DCPMV943AK087EFNJB -- Fix the login bug`,
		RunE: func(cmd *cobra.Command, args []string) error {
			var err error
			if prompt, err = promptOf(prompt, args); err != nil {
				return err
			}
			if strings.TrimSpace(prompt) == "" {
				return usageError{errors.New("give the prompt after --, or with --prompt")}
			}
			if worktre && noWorktree {
				return usageError{errors.New("give --worktree or --no-worktree, not both")}
			}
			switch {
			case len(runs) == 0 && len(sessions) == 0:
				return usageError{errors.New("give a --run for each harness, or a --session for each session")}
			case len(runs) > 0 && len(sessions) > 0:
				return usageError{errors.New("give --run or --session, not both")}
			case len(sessions) > 0 && (worktre || noWorktree || wtFolder != ""):
				return usageError{errors.New("sessions that are there already keep their folders: --session takes no worktree flags")}
			}
			req := ipc.FanOutNewRequest{Name: nm, Prompt: prompt, GroupID: group, WorktreeFolder: wtFolder, Sessions: sessions}
			switch {
			case noWorktree:
				req.Worktree = new(false)
			case worktre:
				req.Worktree = new(true)
			}
			if err := takeOn(on); err != nil {
				return err
			}
			if dir != "" && targetHost == "" { // a host's folder is the host's to check
				if req.Dir, err = filepath.Abs(dir); err != nil {
					return err
				}
				if st, err := os.Stat(req.Dir); err != nil || !st.IsDir() {
					return fmt.Errorf("%s isn't a folder", req.Dir)
				}
			} else if dir != "" {
				req.Dir = dir
			}
			switch { // a folder here is a whole path; a host's is the host's
			case targetHost != "", wtFolder == "", wtFolder == worktree.Beside, wtFolder == worktree.Inside,
				wtFolder == "~", strings.HasPrefix(wtFolder, "~/"):
			default:
				if req.WorktreeFolder, err = filepath.Abs(wtFolder); err != nil {
					return err
				}
			}
			if dir == "" && group == "" && ws == "" && len(sessions) == 0 {
				req.Dir = defaultCwd()
				if targetHost != "" {
					req.Dir = "~" // the host's home
				}
			}
			return withClient(cmd.Context(), func(c *client, snap snapshot) error {
				if req.Runs, err = fanOutRuns(snap, runs); err != nil {
					return err
				}
				if req.WorkspaceID, err = workspaceFlag(snap, ws); err != nil {
					return err
				}
				var out ipc.FanOutResult
				if err := c.call(ipc.OpFanOutNew, req, &out); err != nil {
					return err
				}
				if len(sessions) > 0 {
					return reportFanOut(cmd, out, "Sent the prompt in", "was left out")
				}
				return reportFanOut(cmd, out, "Started", "didn't start")
			})
		},
	}
	f := cmd.Flags()
	f.StringArrayVar(&runs, "run", nil, "a harness to run the prompt in, with its settings (repeat it)")
	f.StringArrayVar(&sessions, "session", nil, "a session to send the prompt to, by id, in place of --run (repeat it)")
	f.StringVar(&dir, "dir", "", "the folder its sessions start from (default: the current folder, or --group's path)")
	f.StringVar(&group, "group", "", "the id of the top-level group or folder it goes in (default: the top of its workspace)")
	f.StringVar(&ws, "workspace", "", "the workspace it goes in, by id, when it's in no group (default: the default workspace)")
	f.StringVar(&nm, "name", "", "the fan-out's name (default: the prompt's first line)")
	f.StringVar(&prompt, "prompt", "", "the prompt (or give it after --)")
	f.BoolVar(&noWorktree, "no-worktree", false, "start every session in the folder itself, not in worktrees of its own")
	f.StringVar(&on, "on", "", "make it on this Remote host: its folder, harnesses and groups are the host's")
	f.StringVar(&wtFolder, "worktree-folder", "", `where the worktrees go: a folder, "beside" the repo, "inside" it, or "state" for acmd's own (default: the worktrees.folder setting)`)
	f.BoolVar(&worktre, "worktree", false, "give each session its own worktree, and fail if the folder isn't in a git repo (default: when it is)")
	return cmd
}

func newFanOutAddCmd() *cobra.Command {
	var runs []string
	var on string
	cmd := &cobra.Command{
		Use:     "add <fan-out id> --run <harness[:key=value,…]> --run …",
		Short:   "Run a fan-out's prompt in more harnesses, adding a session for each",
		Example: `  acmd fanout add 01JFAN --run antigravity --run claude:model=haiku`,
		Args:    cobra.ExactArgs(1),
		RunE: func(cmd *cobra.Command, args []string) error {
			if err := takeOn(on); err != nil {
				return err
			}
			return withClient(cmd.Context(), func(c *client, snap snapshot) error {
				g, err := resolveGroup(snap, args[0]) // with --on, the host's snapshot
				if err != nil {
					return err
				}
				if !g.IsFanOut() {
					return fmt.Errorf("%q isn't a fan-out", g.Name)
				}
				req := ipc.FanOutAddRequest{GroupID: g.ID}
				if req.Runs, err = fanOutRuns(snap, runs); err != nil {
					return err
				}
				var out ipc.FanOutResult
				if err := c.call(ipc.OpFanOutAdd, req, &out); err != nil {
					return err
				}
				return reportFanOut(cmd, out, "Added", "didn't start")
			})
		},
	}
	cmd.Flags().StringArrayVar(&runs, "run", nil, "a harness to run the prompt in, with its settings (repeat it)")
	cmd.Flags().StringVar(&on, "on", "", "the Remote host the fan-out is on")
	_ = cmd.MarkFlagRequired("run")
	return cmd
}

// takeOn makes --on the host the command runs against, as --host does.
func takeOn(on string) error {
	if on == "" {
		return nil
	}
	if targetHost != "" && targetHost != on {
		return usageError{errors.New("give --on or --host, not both")}
	}
	targetHost = on
	return nil
}

// fanOutRuns reads --run flags: a harness, by name or a kind, then its
// settings after a colon, comma separated (claude:model=opus,effort=high).
func fanOutRuns(snap snapshot, flags []string) ([]ipc.FanOutRun, error) {
	runs := make([]ipc.FanOutRun, 0, len(flags))
	for _, spec := range flags {
		name, rest, _ := strings.Cut(spec, ":")
		r := ipc.FanOutRun{}
		var err error
		if r.HarnessID, r.HarnessKind, err = pickHarness(harnessChoices(snap.Harnesses), name); err != nil {
			return nil, fmt.Errorf("--run %q: %w", spec, err)
		}
		if r.HarnessID == "" && r.HarnessKind == "" {
			return nil, usageError{fmt.Errorf("--run %q: name a harness", spec)}
		}
		if r.HarnessKind == core.HarnessTerminal {
			return nil, usageError{fmt.Errorf("--run %q: a fan-out runs its prompt in an agent, not a terminal", spec)}
		}
		if rest = strings.TrimSpace(rest); rest != "" {
			if r.Settings, err = applySettings(nil, strings.Split(rest, ","), nil); err != nil {
				return nil, usageError{fmt.Errorf("--run %q: %w", spec, err)}
			}
		}
		runs = append(runs, r)
	}
	return runs, nil
}

// reportFanOut prints what a fan-out op did: the fan-out, its new sessions
// and the runs that didn't start. With every run failed, it fails.
// reportFanOut prints the fan-out and its sessions: verb is what was done
// ("Started"), and missed what happened to a run or session that failed
// ("didn't start").
func reportFanOut(cmd *cobra.Command, out ipc.FanOutResult, verb, missed string) error {
	if done, err := emitJSON(cmd, out); done {
		return err
	}
	w := cmd.OutOrStdout()
	if out.Group != nil {
		fmt.Fprintf(w, "%s fan-out %q (%s)", verb, out.Group.Name, out.Group.ID)
		if out.Group.FanOut != nil {
			fmt.Fprintf(w, " in %s", setup.Tilde(out.Group.FanOut.Dir, homeDir()))
		}
		fmt.Fprintln(w, ":")
	}
	for _, s := range out.Sessions {
		where := ""
		if s.Worktree != "" {
			where = ", in worktree " + setup.Tilde(s.Worktree, homeDir())
		}
		fmt.Fprintf(w, "  %s  %s%s\n", s.ID, cmpOr(s.Name, "(unnamed)"), where)
	}
	for _, f := range out.Failed {
		fmt.Fprintf(cmd.ErrOrStderr(), "  %s %s: %s\n", f.Harness, missed, f.Error)
	}
	if len(out.Failed) > 0 {
		return fmt.Errorf("%d of %d %s", len(out.Failed), len(out.Failed)+len(out.Sessions), missed)
	}
	return nil
}
