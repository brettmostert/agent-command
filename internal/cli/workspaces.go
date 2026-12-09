package cli

import (
	"errors"
	"fmt"
	"strings"
	"text/tabwriter"

	"github.com/spf13/cobra"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// `acmd workspace`: the top level, above groups and folders. Every host has
// a default workspace, named after it, that can't be archived.

func newWorkspaceCmd() *cobra.Command {
	cmd := &cobra.Command{Use: "workspace", Short: "Manage workspaces: the top level, above groups and folders"}
	cmd.AddCommand(newWorkspaceListCmd(), newWorkspaceFindCmd(), newWorkspaceCreateCmd(), newWorkspaceEditCmd(), newWorkspaceSetupCmd(),
		newWorkspaceArchiveCmd(), newWorkspaceUnarchiveCmd(), newWorkspaceMoveCmd())
	return cmd
}

func newWorkspaceListCmd() *cobra.Command {
	var archived bool
	cmd := &cobra.Command{
		Use:   "list",
		Short: "List workspaces",
		Args:  cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error {
			return withClient(cmd.Context(), func(_ *client, snap snapshot) error {
				shown := []*ipc.Workspace{}
				for _, w := range snap.Snapshot.Workspaces {
					if w.ArchivedAt.IsZero() || archived {
						shown = append(shown, w)
					}
				}
				if done, err := emitJSON(cmd, shown); done {
					return err
				}
				groups, sessions := map[[2]string]int{}, map[[2]string]int{}
				for _, g := range snap.Groups {
					if g.ArchivedAt.IsZero() {
						groups[[2]string{g.Host, g.WorkspaceID}]++
					}
				}
				for _, s := range snap.Sessions {
					if s.Status != core.StatusArchived {
						sessions[[2]string{s.Host, s.WorkspaceID}]++
					}
				}
				tw := tabwriter.NewWriter(cmd.OutOrStdout(), 0, 0, 2, ' ', 0)
				fmt.Fprintln(tw, "ID\tWORKSPACE\tGROUPS\tSESSIONS\tPATH\tLINKS\tSTATE")
				for _, w := range snap.Workspaces {
					if !w.ArchivedAt.IsZero() && !archived {
						continue
					}
					state := ""
					if !w.ArchivedAt.IsZero() {
						state = "archived"
					}
					k := [2]string{w.Host, w.ID}
					fmt.Fprintf(tw, "%s\t%s\t%d\t%d\t%s\t%d\t%s\n", w.ID, w.Title(), groups[k], sessions[k], tildeHome(w.Path), len(w.Links), state)
				}
				return tw.Flush()
			})
		},
	}
	cmd.Flags().BoolVar(&archived, "archived", false, "include archived workspaces")
	return cmd
}

// foundWorkspace is a workspace as acmd workspace find --json has it.
type foundWorkspace struct {
	ID       string `json:"id"`
	Name     string `json:"name"`
	Host     string `json:"host,omitempty"`
	Path     string `json:"path,omitempty"`
	Default  bool   `json:"default,omitempty"`
	Archived bool   `json:"archived,omitempty"`
}

func newWorkspaceFindCmd() *cobra.Command {
	return &cobra.Command{
		Use:   "find <name>",
		Short: "Print the ids of the workspaces whose name has this in it",
		Long: "Prints the id of each workspace whose name has <name> in it, ignoring case, archived ones included:\n" +
			"this machine's and your Remote hosts'. Workspace commands take ids. With one match it exits 0; with\n" +
			"none, or more than one, it exits 1 (with all of them printed).",
		Args: cobra.ExactArgs(1),
		RunE: func(cmd *cobra.Command, args []string) error {
			return withClient(cmd.Context(), func(_ *client, snap snapshot) error {
				text := strings.ToLower(strings.TrimSpace(args[0]))
				var ids []string
				found := []foundWorkspace{}
				for _, w := range snap.Workspaces {
					if text != "" && strings.Contains(strings.ToLower(w.Name), text) {
						ids = append(ids, w.ID)
						found = append(found, foundWorkspace{ID: w.ID, Name: w.Name, Host: w.Host, Path: w.Path, Default: w.IsDefault(),
							Archived: !w.ArchivedAt.IsZero()})
					}
				}
				return printFound(cmd, ids, found, "workspace", args[0])
			})
		},
	}
}

// parseLinks reads --link values: "Name=URL", or a URL alone.
func parseLinks(values []string) []core.Link {
	var out []core.Link
	for _, v := range values {
		name, url, ok := strings.Cut(v, "=")
		if !ok || strings.Contains(name, "://") {
			name, url = "", v
		}
		out = append(out, core.Link{Name: strings.TrimSpace(name), URL: strings.TrimSpace(url)})
	}
	return out
}

const linkUsage = `a link, as "Name=URL" or a URL alone (repeat it for more)`

func newWorkspaceCreateCmd() *cobra.Command {
	var description, folder string
	var links []string
	cmd := &cobra.Command{
		Use:   "create <name>",
		Short: "Create a workspace",
		Args:  cobra.ExactArgs(1),
		RunE: func(cmd *cobra.Command, args []string) error {
			path, err := folderPath(folder)
			if err != nil {
				return err
			}
			return withClient(cmd.Context(), func(c *client, _ snapshot) error {
				var w ipc.Workspace
				if err := c.mutate(ipc.Mutation{Kind: ipc.MutWorkspaceCreate, Text: args[0], Description: description, Path: path,
					Links: parseLinks(links)}, &w); err != nil {
					return err
				}
				if w.Path != "" {
					fmt.Fprintf(cmd.OutOrStdout(), "Created workspace %q at %s: %s\n", w.Name, tildeHome(w.Path), w.ID)
				} else {
					fmt.Fprintf(cmd.OutOrStdout(), "Created workspace %q: %s\n", w.Name, w.ID)
				}
				return nil
			})
		},
	}
	cmd.Flags().StringVar(&description, "description", "", "what it's for")
	cmd.Flags().StringVar(&folder, "folder", "", "its folder, made if it's missing: new groups and sessions in it start there")
	cmd.Flags().StringArrayVar(&links, "link", nil, linkUsage)
	return cmd
}

func newWorkspaceEditCmd() *cobra.Command {
	var name, description, folder string
	var links []string
	var clearPath, clearLinks bool
	cmd := &cobra.Command{
		Use:   "edit <workspace id>",
		Short: "Change a workspace's name, description, folder or links",
		Long: "Changes what's given and keeps the rest. --link replaces the links; --clear-links removes\n" +
			"them, and --clear-folder makes it virtual.",
		Args: cobra.ExactArgs(1),
		RunE: func(cmd *cobra.Command, args []string) error {
			if folder != "" && clearPath {
				return usageError{errors.New("give a folder, or --clear-folder")}
			}
			path, err := folderPath(folder)
			if err != nil {
				return err
			}
			return withClient(cmd.Context(), func(c *client, snap snapshot) error {
				w, err := resolveWorkspace(snap, args[0])
				if err != nil {
					return err
				}
				m := ipc.Mutation{Kind: ipc.MutWorkspaceEdit, WorkspaceID: w.ID, Text: w.Name, Description: w.Description,
					Path: w.Path, Links: w.Links}
				flags := cmd.Flags()
				if flags.Changed("name") {
					m.Text = name
				}
				if flags.Changed("description") {
					m.Description = description
				}
				if path != "" {
					m.Path = path
				}
				if clearPath {
					m.Path = ""
				}
				if flags.Changed("link") {
					m.Links = parseLinks(links)
				}
				if clearLinks {
					m.Links = nil
				}
				return c.mutate(m, nil)
			})
		},
	}
	cmd.Flags().StringVar(&name, "name", "", "its new name")
	cmd.Flags().StringVar(&description, "description", "", "what it's for")
	cmd.Flags().StringVar(&folder, "folder", "", "its folder, made if it's missing")
	cmd.Flags().BoolVar(&clearPath, "clear-folder", false, "take its folder away: it's virtual")
	cmd.Flags().StringArrayVar(&links, "link", nil, linkUsage+"; replaces its links")
	cmd.Flags().BoolVar(&clearLinks, "clear-links", false, "remove its links")
	return cmd
}

func newWorkspaceSetupCmd() *cobra.Command {
	var remove bool
	cmd := &cobra.Command{
		Use:   "setup <workspace id> <command>|--clear",
		Short: "Set the command run in each new worktree made from inside a workspace, before its agent starts",
		Long: "The command runs in the new worktree, in the session, so you see its output. If it fails, the\n" +
			"agent doesn't start. A folder's own command is used in its place, and it in place of the\n" +
			"worktrees.setup setting. --clear removes the workspace's.",
		Args: cobra.RangeArgs(1, 2),
		RunE: func(cmd *cobra.Command, args []string) error {
			if remove == (len(args) == 2) {
				return usageError{errors.New("give a command, or --clear")}
			}
			return withClient(cmd.Context(), func(c *client, snap snapshot) error {
				w, err := resolveWorkspace(snap, args[0])
				if err != nil {
					return err
				}
				m := ipc.Mutation{Kind: ipc.MutWorkspaceSetup, WorkspaceID: w.ID, Host: w.Host}
				if !remove {
					m.Text = args[1]
				}
				return c.mutate(m, nil)
			})
		},
	}
	cmd.Flags().BoolVar(&remove, "clear", false, "remove its setup command")
	return cmd
}

// workspaceSessions counts w's live groups and sessions, and the running
// sessions among them.
func workspaceSessions(snap snapshot, w *core.Workspace) (groups, n, running int) {
	for _, g := range snap.Groups {
		if g.Host == w.Host && g.WorkspaceID == w.ID && g.ArchivedAt.IsZero() {
			groups++
		}
	}
	for _, s := range snap.Sessions {
		if s.Host == w.Host && s.WorkspaceID == w.ID && s.Status != core.StatusArchived {
			n++
			if !s.Stopped() {
				running++
			}
		}
	}
	return groups, n, running
}

func newWorkspaceArchiveCmd() *cobra.Command {
	var yes bool
	cmd := &cobra.Command{
		Use:   "archive <workspace id>",
		Short: "Archive a workspace, its groups and its sessions",
		Args:  cobra.ExactArgs(1),
		RunE: func(cmd *cobra.Command, args []string) error {
			return withClient(cmd.Context(), func(c *client, snap snapshot) error {
				w, err := resolveWorkspace(snap, args[0])
				if err != nil {
					return err
				}
				if w.IsDefault() {
					return errors.New("the default workspace can't be archived")
				}
				groups, n, running := workspaceSessions(snap, w)
				q := fmt.Sprintf("Archive workspace %q, its %d group(s) and %d session(s)? %d running session(s) will be stopped (conversations are kept).",
					w.Name, groups, n, running)
				if err := confirm(cmd.InOrStdin(), cmd.OutOrStdout(), yes, q); err != nil {
					return err
				}
				return c.mutate(ipc.Mutation{Kind: ipc.MutWorkspaceArchive, WorkspaceID: w.ID}, nil)
			})
		},
	}
	cmd.Flags().BoolVarP(&yes, "yes", "y", false, "don't ask for confirmation")
	return cmd
}

func newWorkspaceUnarchiveCmd() *cobra.Command {
	var sessions bool
	var as string
	cmd := &cobra.Command{
		Use:   "unarchive <workspace id>",
		Short: "Bring an archived workspace back, with the groups archived with it",
		Args:  cobra.ExactArgs(1),
		RunE: func(cmd *cobra.Command, args []string) error {
			return withClient(cmd.Context(), func(c *client, snap snapshot) error {
				w, err := resolveWorkspace(snap, args[0])
				if err != nil {
					return err
				}
				if w.ArchivedAt.IsZero() {
					return fmt.Errorf("%s isn't archived", w.Name)
				}
				err = c.mutate(ipc.Mutation{Kind: ipc.MutWorkspaceUnarchive, WorkspaceID: w.ID, Flag: sessions, Text: as}, nil)
				if as == "" && hasCode(err, ipc.CodeConflict) {
					return fmt.Errorf("can't unarchive %s: another workspace has that name. Unarchive it under a new one: acmd workspace unarchive %s --as %s",
						w.Name, shellQuote(w.ID), shellQuote(w.Name+" 2"))
				}
				return err
			})
		},
	}
	cmd.Flags().BoolVar(&sessions, "sessions", false, "also unarchive the sessions archived with it (as paused)")
	cmd.Flags().StringVar(&as, "as", "", "bring it back under this name (when another workspace has taken its own)")
	return cmd
}

func newWorkspaceMoveCmd() *cobra.Command {
	var after, before string
	cmd := &cobra.Command{
		Use:   "move <workspace id> --after|--before <workspace id>",
		Short: "Move a workspace in the order: right after or right before another",
		Args:  cobra.ExactArgs(1),
		RunE: func(cmd *cobra.Command, args []string) error {
			if (after == "") == (before == "") {
				return usageError{errors.New("give --after or --before")}
			}
			return withClient(cmd.Context(), func(c *client, snap snapshot) error {
				w, err := resolveWorkspace(snap, args[0])
				if err != nil {
					return err
				}
				next, err := resolveWorkspace(snap, after+before)
				if err != nil {
					return err
				}
				m := ipc.Mutation{Kind: ipc.MutWorkspaceMove, WorkspaceID: w.ID}
				if after != "" {
					m.After = next.ID
				} else {
					m.Before = next.ID
				}
				return c.mutate(m, nil)
			})
		},
	}
	cmd.Flags().StringVar(&after, "after", "", "the workspace it goes right after")
	cmd.Flags().StringVar(&before, "before", "", "the workspace it goes right before")
	return cmd
}

func newGroupWorkspaceCmd() *cobra.Command {
	return &cobra.Command{
		Use:   "workspace <group id> <workspace id>",
		Short: "Move a group, with the groups and sessions in it, to the top of another workspace",
		Args:  cobra.ExactArgs(2),
		RunE: func(cmd *cobra.Command, args []string) error {
			return withClient(cmd.Context(), func(c *client, snap snapshot) error {
				g, err := resolveGroup(snap, args[0])
				if err != nil {
					return err
				}
				w, err := liveWorkspace(snap, args[1])
				if err != nil {
					return err
				}
				return c.mutate(ipc.Mutation{Kind: ipc.MutGroupWorkspace, GroupID: g.ID, WorkspaceID: w.ID, Host: g.Host}, nil)
			})
		},
	}
}

// workspaceFlag resolves a --workspace value: "" for none given.
func workspaceFlag(snap snapshot, id string) (string, error) {
	if id == "" {
		return "", nil
	}
	w, err := liveWorkspace(snap, id)
	if err != nil {
		return "", err
	}
	return w.ID, nil
}
