package cli

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"slices"
	"strings"

	"github.com/spf13/cobra"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/editor"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/paths"
	"github.com/brettmostert/agent-command/internal/remote/api"
	"github.com/brettmostert/agent-command/internal/setup"
)

// Commands that start, resume and open sessions. The sessions themselves show in
// the app.

type newOptions struct {
	group       string // a group's id
	newGroup    string // a group to make, by name
	workspace   string // a workspace's id, for one in no group or a new group
	cwd         string
	name        string
	description string
	prompt      string
	harness     string
	remote      *bool  // nil: [remote] new_sessions_remote
	parent      string // the session starting it: ACMD_SESSION_ID
	worktree    bool   // start it in a new worktree, on branch acmd/<branch>
	branch      string
}

func newNewCmd() *cobra.Command {
	var (
		o                newOptions
		remote, noRemote bool
		noParent         bool
		on               remoteNewOptions
	)
	cmd := &cobra.Command{
		Use:   "new [--on <host> [--dir <folder there>]] [-- <first prompt>]",
		Short: "Start a new session hosted by acmd, in the default harness unless --harness names another",
		Long: "Starts an interactive `claude` in a folder (default: this one), hosted by acmd, and lists it in the app.\n" +
			"A folder Claude hasn't trusted yet shows Claude's trust prompt in the session.\n" +
			"Without --harness it starts in the default harness (default_harness, else the first one installed).\n" +
			"--harness names a harness (acmd harness list), or a kind (claude, antigravity) for that kind's\n" +
			"default; --harness terminal starts a shell. The harness's own arguments are added to the session's.\n" +
			"--remote makes it a Remote session (clients of Hosting can use it), --no-remote a local one;\n" +
			"without either, [remote] new_sessions_remote in acmd's config decides.\n\n" +
			"Run inside a session, the new one is that session's child: it starts in its parent's group\n" +
			"(unless --group or --workspace says where), and the app shows it under its parent.\n" +
			"--no-parent starts it on its own. With --host or --on it has no parent.\n\n" +
			"--worktree starts it in a new git worktree of the folder's repo, on a new branch acmd/<name>,\n" +
			"where worktrees.folder says. --branch names it (and implies --worktree); by default it's named\n" +
			"after the session, else the harness, numbered when the name is taken. It fails outside a repo.\n\n" +
			"--on <host> starts it on a Remote host instead (see acmd remote list), in --dir there\n" +
			"(default: the host's home), and adds it here. It's a Remote session on the host; the\n" +
			"--harness names one of the host's harnesses. See acmd remote --help for exit codes.",
		RunE: func(cmd *cobra.Command, args []string) error {
			var err error
			if o.prompt, err = promptOf(o.prompt, args); err != nil {
				return err
			}
			o.worktree = o.worktree || o.branch != ""
			if on.host != "" && targetHost != "" {
				return errors.New("--on adds a host's session here; --host runs on the host: give one")
			}
			if on.host != "" {
				for _, f := range []string{"cwd", "description", "remote", "no-remote"} {
					if cmd.Flags().Changed(f) {
						return fmt.Errorf("--%s isn't for a session on a Remote host (--on); use --dir for its folder there", f)
					}
				}
				return startRemoteSession(cmd, o, on)
			}
			if on.dir != "" {
				return errors.New("--dir is the folder on a Remote host, with --on; use --cwd here")
			}
			if o.remote, err = remoteFlag(remote, noRemote); err != nil {
				return err
			}
			// With a group and no folder, a folder's path is where it starts;
			// startOnHost falls back to the current folder for a group.
			if o.group != "" && o.newGroup != "" {
				return usageError{errors.New("give --group (a group's id) or --new-group (a name), not both")}
			}
			if o.cwd == "" && o.group == "" && o.newGroup == "" && o.workspace == "" {
				o.cwd = defaultCwd()
			}
			if !noParent && targetHost == "" { // its parent is a session on this machine
				o.parent = os.Getenv("ACMD_SESSION_ID")
			}
			s, err := startSession(cmd.Context(), o)
			if err != nil {
				return err
			}
			fmt.Fprintf(cmd.OutOrStdout(), "Started %s in %s (%s).\n", nameOf(s), setup.Tilde(s.Cwd, homeDir()), s.Ref())
			return nil
		},
	}
	f := cmd.Flags()
	f.StringVar(&o.group, "group", "", "the group to put it in, by id (acmd group find <name> finds it)")
	f.StringVar(&o.newGroup, "new-group", "", "make a group with this name, and put it in")
	f.StringVar(&o.workspace, "workspace", "", "the workspace to put it in, by id, when it's in no group or a new group (default: the default workspace)")
	f.StringVar(&o.cwd, "cwd", "", "folder to start in (default: the current folder)")
	f.StringVar(&o.name, "name", "", "session name (default: the agent's)")
	f.StringVar(&o.description, "description", "", "session description")
	f.StringVar(&o.harness, "harness", "", "the harness it runs in, by name; a kind (claude, antigravity) for its default; or terminal")
	f.BoolVar(&remote, "remote", false, "make it a Remote session (default: [remote] new_sessions_remote)")
	f.BoolVar(&noRemote, "no-remote", false, "make it a local session, not Remote")
	f.BoolVar(&noParent, "no-parent", false, "inside a session, start it on its own, not as that session's child")
	f.BoolVar(&o.worktree, "worktree", false, "start it in a new git worktree of the folder's repo, on its own branch")
	f.StringVar(&o.branch, "branch", "", "with a worktree: its name, as acmd/<name> (default: the session's name, else the harness's); implies --worktree")
	f.StringVar(&o.prompt, "prompt", "", "the first prompt (or give it after --)")
	f.StringVar(&on.host, "on", "", "start it on this Remote host, and add it here")
	f.StringVar(&on.dir, "dir", "", "with --on: the folder on the host (default: its home)")
	_ = cmd.RegisterFlagCompletionFunc("on", func(*cobra.Command, []string, string) ([]string, cobra.ShellCompDirective) {
		return hostNames(), cobra.ShellCompDirectiveNoFileComp
	})
	return cmd
}

// promptOf is the first prompt: --prompt, or the words after --.
func promptOf(flag string, args []string) (string, error) {
	words := strings.TrimSpace(strings.Join(args, " "))
	if flag != "" && words != "" {
		return "", errors.New("give the first prompt with --prompt or after --, not both")
	}
	return strings.TrimSpace(flag + words), nil
}

// remoteNewOptions are acmd new --on's: the Remote host, and the folder there.
type remoteNewOptions struct{ host, dir string }

// startRemoteSession starts a session on a Remote host, and adds it here.
func startRemoteSession(cmd *cobra.Command, o newOptions, on remoteNewOptions) error {
	req := ipc.RemoteNewRequest{Host: on.host, Dir: cmp.Or(on.dir, "~"), Name: o.name, Prompt: o.prompt, Worktree: o.worktree, Branch: o.branch}
	var w ipc.Session
	err := withDaemon(cmd, func(c *client) error {
		if sel := strings.ToLower(o.harness); sel == core.HarnessTerminal || core.IsHarnessKind(sel) {
			req.HarnessKind = sel // the host's own default of that kind
		} else if o.harness != "" {
			var hs api.Harnesses
			if err := c.call(ipc.OpRemoteHarnesses, ipc.RemoteHostRef{Host: on.host}, &hs); err != nil {
				return err
			}
			var err error
			if req.HarnessID, req.HarnessKind, err = pickHarness(remoteHarnessChoices(hs), o.harness); err != nil {
				return err
			}
		}
		if o.group != "" || o.newGroup != "" {
			snap, err := c.snapshot()
			if err != nil {
				return err
			}
			// The host's group: it keeps its own, and the session starts there.
			g, err := groupFor(c, snap, o.group, o.newGroup, on.host)
			if err != nil {
				return err
			}
			req.GroupID = g.ID
		}
		return c.hostCall(on.host, ipc.OpRemoteNew, req, &w)
	})
	if err != nil {
		return err
	}
	s := w.Core()
	fmt.Fprintf(cmd.OutOrStdout(), "Started %s on %s in %s (%s).\n", nameOf(s), on.host, cmp.Or(s.Cwd, req.Dir), s.Ref())
	return nil
}

func startSession(ctx context.Context, o newOptions) (*core.Session, error) {
	if targetHost != "" {
		// The folder and the harness are the host's to check: "~" and relative
		// paths start at its home, and no harness means its default.
		return startOnHost(ctx, o, o.cwd)
	}
	p, err := paths.Default()
	if err != nil {
		return nil, err
	}
	// A broken config.toml stops here, before a session that would fail to start.
	if _, err := config.Load(p.Config()); err != nil {
		return nil, err
	}
	if o.cwd == "" { // a folder's path, or the current folder (startOnHost)
		return startOnHost(ctx, o, "")
	}
	dir, err := filepath.Abs(o.cwd)
	if err != nil {
		return nil, err
	}
	if st, err := os.Stat(dir); err != nil || !st.IsDir() {
		return nil, fmt.Errorf("%s isn't a folder", dir)
	}
	return startOnHost(ctx, o, dir)
}

// defaultCwd is where a session starts with no folder given: the current
// folder, or with --host the host's home.
func defaultCwd() string {
	if targetHost != "" {
		return "~"
	}
	wd, _ := os.Getwd()
	return wd
}

// workspacePath is workspace id's path in snap ("" the default's), or "".
func workspacePath(snap snapshot, id string) string {
	if id == "" {
		id = core.DefaultWorkspace
	}
	for _, w := range snap.Workspaces {
		if w.Host == "" && w.ID == id {
			return w.Path
		}
	}
	return ""
}

// startOnHost asks the daemon (this machine's, or with --host the host's) to
// start the session in dir.
func startOnHost(ctx context.Context, o newOptions, dir string) (*core.Session, error) {
	var s ipc.Session
	err := withClient(ctx, func(c *client, snap snapshot) error {
		req := ipc.NewRequest{Cwd: dir, Name: o.name, Description: o.description, Prompt: o.prompt, Remote: o.remote,
			Worktree: o.worktree, Branch: o.branch}
		// ACMD_SESSION_ID is a session of this machine's daemon, unless the
		// shell outlived it or runs against another one: then it has no parent.
		if i := slices.IndexFunc(snap.Sessions, func(s *core.Session) bool { return s.ID == o.parent && !s.OnHost() }); o.parent != "" && i >= 0 {
			req.Parent = o.parent
		}
		var err error
		if req.HarnessID, req.HarnessKind, err = pickHarness(harnessChoices(snap.Harnesses), o.harness); err != nil {
			return err
		}
		ws, err := workspaceFlag(snap, o.workspace)
		if err != nil {
			return err
		}
		req.WorkspaceID = ws
		if o.group != "" || o.newGroup != "" {
			g, err := groupIn(c, snap, o.group, o.newGroup, ws, "")
			if err != nil {
				return err
			}
			req.GroupID, req.WorkspaceID = g.ID, g.WorkspaceID
			if req.Cwd == "" && !g.IsFolder() && workspacePath(snap, g.WorkspaceID) == "" {
				req.Cwd = defaultCwd()
			}
		} else if req.Cwd == "" && workspacePath(snap, ws) == "" {
			req.Cwd = defaultCwd()
		}
		// An empty Cwd here is a folder's: the daemon starts it at the folder's path.
		return c.call(ipc.OpNew, req, &s)
	})
	return s.Core(), err
}

func newResumeCmd() *cobra.Command {
	var all bool
	cmd := &cobra.Command{
		Use:   "resume <id> | --all",
		Short: "Resume stopped sessions, or an agent's own session by its agent id",
		Long: "Resumes a stopped session by its id. An id that isn't an acmd session's is an agent's own\n" +
			"session id (acmd list --resumable shows them): it's resumed where it is, here or on a host.",
		RunE: func(cmd *cobra.Command, args []string) error {
			if all == (len(args) == 1) || len(args) > 1 {
				return errors.New("give one session, or --all")
			}
			return withClient(cmd.Context(), func(c *client, snap snapshot) error {
				var targets []*core.Session
				if all {
					for _, s := range snap.Sessions {
						if s.Status == core.StatusPaused && s.ClaudeSessionID != "" { // --all: not finished ones
							targets = append(targets, s)
						}
					}
				} else {
					s, err := resolveSession(snap, args[0])
					if errors.Is(err, core.ErrNoMatch) { // an agent's own session acmd doesn't have
						return resumeAgentSession(cmd, c, args[0], err)
					}
					if err != nil {
						return err
					}
					targets = append(targets, s)
				}
				var errs []error
				for _, s := range targets {
					if !s.Stopped() {
						fmt.Fprintf(cmd.OutOrStdout(), "%s is already running.\n", nameOf(s))
						continue
					}
					var w ipc.Session
					if err := c.call(ipc.OpResume, ipc.Mutation{Targets: []ipc.Target{targetOf(s)}}, &w); err != nil {
						errs = append(errs, fmt.Errorf("%s: %w", nameOf(s), err))
						continue
					}
					r := w.Core()
					fmt.Fprintf(cmd.OutOrStdout(), "Resumed %s (%s).\n", nameOf(r), r.Ref())
				}
				if all && len(targets) == 0 {
					fmt.Fprintln(cmd.OutOrStdout(), "No paused sessions.")
				}
				return errors.Join(errs...)
			})
		},
	}
	cmd.Flags().BoolVar(&all, "all", false, "resume every paused session")
	return cmd
}

// resumeAgentSession resumes one of an agent's own sessions by its agent id
// (or 8 characters of it or more), wherever session.list finds it: here, or
// on a host, which runs it. notFound is what to say when nothing has it.
func resumeAgentSession(cmd *cobra.Command, c *client, id string, notFound error) error {
	id = strings.ToLower(strings.TrimSpace(id))
	rows, _, err := resumableSessions(c, ipc.SessionFilter{Archived: true})
	if err != nil {
		return err
	}
	var found []*ipc.Session
	for _, r := range rows {
		if r.ClaudeSessionID == id || len(id) >= 8 && strings.HasPrefix(r.ClaudeSessionID, id) {
			found = append(found, r)
		}
	}
	switch {
	case len(found) == 0:
		return notFound
	case len(found) > 1:
		return &ExitError{Code: exitInvalid, Err: fmt.Errorf("%d sessions' agent ids start with %s: give more of it", len(found), id)}
	}
	r := found[0]
	var w ipc.Session
	if r.Host != "" {
		err = c.call(ipc.OpRemoteNew, ipc.RemoteNewRequest{Host: r.Host, HarnessID: r.HarnessID, HarnessKind: r.HarnessKind, Resume: r.ClaudeSessionID}, &w)
	} else {
		err = c.call(ipc.OpNew, ipc.NewRequest{HarnessID: r.HarnessID, HarnessKind: r.HarnessKind, Resume: r.ClaudeSessionID}, &w)
	}
	if err != nil {
		return err
	}
	s := w.Core()
	if s.Host != "" {
		fmt.Fprintf(cmd.OutOrStdout(), "Resumed %s (%s) on %s.\n", nameOf(s), s.Ref(), s.Host)
		return nil
	}
	fmt.Fprintf(cmd.OutOrStdout(), "Resumed %s (%s).\n", nameOf(s), s.Ref())
	return nil
}

func newOpenCmd() *cobra.Command {
	var preset, target string
	cmd := &cobra.Command{
		Use:   "open <id>",
		Short: "Open a session's folder in your editor",
		Args:  cobra.ExactArgs(1),
		RunE: func(cmd *cobra.Command, args []string) error {
			return withClient(cmd.Context(), func(_ *client, snap snapshot) error {
				s, err := resolveSession(snap, args[0])
				if err != nil {
					return err
				}
				return openSession(cmd.Context(), s, preset, target)
			})
		},
	}
	f := cmd.Flags()
	f.StringVar(&preset, "editor", "", "use this editor once (vscode, cursor, zed, idea)")
	f.StringVar(&target, "target", "", "cwd or git_root (default: config)")
	return cmd
}

func openSession(ctx context.Context, s *core.Session, preset, target string) error {
	p, err := paths.Default()
	if err != nil {
		return err
	}
	cfg, err := config.Load(p.Config())
	if err != nil {
		return err
	}
	e := cfg.Editor
	if preset != "" {
		e = config.Editor{Preset: preset, RunIn: "background", Target: e.Target}
	}
	if target != "" {
		e.Target = target
	}
	if e.Preset == "" {
		return errors.New("no editor chosen yet: run acmd editor set")
	}
	if s.Cwd == "" {
		return errors.New("that session has no folder yet")
	}
	pathList := loginPath()
	op := &editor.Opener{
		Editor: e, Env: loginEnv(p), Launch: editor.Start,
		Look:   func(n string) (string, error) { return setup.LookPathIn(n, pathList) },
		Exists: isExecutableFile,
	}
	return op.Open(ctx, editor.Folder(s.Cwd, e.Target))
}

// bundleID is the app's identity, set in scripts/build-app.sh.
const bundleID = "com.brettmostert.agent-command"

// openApp brings up the app; swappable in tests.
var openApp = func(_ io.Writer, newInstance bool) error {
	switch runtime.GOOS {
	case "linux", "windows":
		return openDesktopUI(newInstance)
	case "darwin":
		if hasBundle(bundleID) {
			return exec.Command("/usr/bin/open", openArgs(thisBinary(), newInstance)...).Run() // #nosec G204 -- fixed program; argv only
		}
		if desktopUI() != "" {
			return openDesktopUI(newInstance)
		}
		return fmt.Errorf("there's no Agent Command app on this Mac: acmd --terminal opens the terminal UI")
	default:
		return fmt.Errorf("there's no Agent Command app on %s: acmd --terminal opens the terminal UI", runtime.GOOS)
	}
}

// brewAcmd is where Homebrew's acmd formula links acmd, which the app runs
// unless told otherwise.
const brewAcmd = "/opt/homebrew/bin/acmd"

// openArgs are the arguments for `open`: the installed app, told to run this
// acmd (ACMD_BIN) when it isn't Homebrew's, such as a dev build.
func openArgs(acmd string, newInstance bool) []string {
	var args []string
	if newInstance {
		args = append(args, "-n")
	}
	args = append(args, "-b", bundleID)
	if acmd != "" && acmd != brewAcmd {
		args = append(args, "--env", "ACMD_BIN="+acmd)
	}
	if newInstance {
		args = append(args, "--args", "--new-instance")
	}
	return args
}

func nameOf(s *core.Session) string {
	if s.Name != "" {
		return fmt.Sprintf("%q", s.Name)
	}
	return "session " + s.Ref()
}

func isExecutableFile(p string) bool {
	st, err := os.Stat(p)
	return err == nil && paths.IsExecutable(st)
}

func homeDir() string {
	h, _ := os.UserHomeDir()
	return h
}
