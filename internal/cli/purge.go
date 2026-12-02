package cli

import (
	"fmt"
	"io"
	"strconv"
	"strings"
	"time"

	"github.com/spf13/cobra"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// `acmd purge`: permanently delete archived sessions, and archived groups
// and workspaces with nothing left in them. The daemon also does it by itself for what's
// been archived longer than archive.clear_after. An agent's conversation is
// kept, so its session can still be resumed.

func newPurgeCmd() *cobra.Command {
	var olderThan string
	var yes bool
	cmd := &cobra.Command{
		Use:   "purge [--older-than 30d]",
		Short: "Permanently delete archived sessions and empty archived groups and workspaces (an agent's conversation is kept)",
		Long: "Permanently delete archived sessions, and archived groups and workspaces with nothing left in them.\n" +
			"An agent's conversation is kept, so its session can still be resumed.\n" +
			"acmd also does this by itself for what's been archived longer than\n" +
			"archive.clear_after (14 days unless you change it; \"0\" never).",
		Args: cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error {
			age, err := parseAge(olderThan)
			if err != nil {
				return err
			}
			return withClient(cmd.Context(), func(c *client, snap snapshot) error {
				cutoff := now().Add(-age)
				var ids []ipc.Target
				for _, s := range snap.Sessions {
					if s.Status == core.StatusArchived && !s.ArchivedAt.After(cutoff) {
						ids = append(ids, targetOf(s))
					}
				}
				groups := emptyArchivedGroups(snap, cutoff)
				spaces := archivedWorkspaces(snap, cutoff)
				out := cmd.OutOrStdout()
				if len(ids) == 0 && len(groups) == 0 && len(spaces) == 0 {
					_, err := fmt.Fprintln(out, "Nothing archived to purge.")
					return err
				}
				q := fmt.Sprintf("Permanently delete %d archived session(s) and %d empty archived group(s)? This can't be undone.", len(ids), len(groups))
				switch {
				case len(spaces) > 0:
					q = fmt.Sprintf("Permanently delete %d archived session(s), %d empty archived group(s) and %d archived workspace(s)? This can't be undone.",
						len(ids), len(groups), len(spaces))
				case len(groups) == 0:
					q = fmt.Sprintf("Permanently delete %d archived session(s)? This can't be undone.", len(ids))
				}
				if err := confirm(cmd.InOrStdin(), out, yes, q); err != nil {
					return err
				}
				for _, g := range groups {
					if err := c.mutate(ipc.Mutation{Kind: ipc.MutGroupDelete, GroupID: g}, nil); err != nil {
						return err
					}
				}
				if len(groups) > 0 {
					fmt.Fprintf(out, "Deleted %d empty archived group(s).\n", len(groups))
				}
				if len(ids) > 0 {
					// A group or workspace a purge leaves empty goes with its last session.
					var res ipc.Results
					if err := c.mutate(ipc.Mutation{Kind: ipc.MutPurge, Targets: ids}, &res); err != nil {
						return err
					}
					if err := reportResults(out, res, "Purged %d session(s).\n"); err != nil {
						return err
					}
				}
				return purgeWorkspaces(c, out, spaces)
			})
		},
	}
	cmd.Flags().StringVar(&olderThan, "older-than", "0d", "only what was archived at least this long ago (e.g. 30d, 12h)")
	cmd.Flags().BoolVarP(&yes, "yes", "y", false, "don't ask for confirmation")
	return cmd
}

// emptyArchivedGroups are this machine's groups archived before cutoff that
// have no session in them or in the groups inside them, outermost only: a
// group's deletion takes the groups inside it.
func emptyArchivedGroups(snap snapshot, cutoff time.Time) []string {
	used := map[string]bool{}
	for _, s := range snap.Sessions {
		if s.Host == "" && s.GroupID != "" {
			used[s.GroupID] = true
		}
	}
	parent := map[string]string{}
	for _, g := range snap.Groups {
		if g.Host == "" {
			parent[g.ID] = g.ParentID
		}
	}
	for id := range used { // a session in an inner group uses its parent too
		if p := parent[id]; p != "" {
			used[p] = true
		}
	}
	empty := map[string]bool{}
	for _, g := range snap.Groups {
		if g.Host == "" && !g.ArchivedAt.IsZero() && !g.ArchivedAt.After(cutoff) && !used[g.ID] {
			empty[g.ID] = true
		}
	}
	var out []string
	for _, g := range snap.Groups {
		// An inner group goes with an outer one that's going; the outer one
		// stays if an inner one isn't archived.
		if !empty[g.ID] || empty[g.ParentID] {
			continue
		}
		live := false
		for _, inner := range snap.Groups {
			live = live || inner.Host == "" && inner.ParentID == g.ID && !empty[inner.ID]
		}
		if !live {
			out = append(out, g.ID)
		}
	}
	return out
}

// parseAge parses durations with a day unit ("30d") as well as Go's.
func parseAge(s string) (time.Duration, error) {
	if days, ok := strings.CutSuffix(s, "d"); ok {
		n, err := strconv.Atoi(days)
		if err != nil || n < 0 {
			return 0, fmt.Errorf("--older-than %q: use e.g. 30d or 12h", s)
		}
		return time.Duration(n) * 24 * time.Hour, nil
	}
	d, err := time.ParseDuration(s)
	if err != nil || d < 0 {
		return 0, fmt.Errorf("--older-than %q: use e.g. 30d or 12h", s)
	}
	return d, nil
}

// archivedWorkspaces are this machine's workspaces archived before cutoff.
// Everything in one was archived with it or before, so a purge empties it.
func archivedWorkspaces(snap snapshot, cutoff time.Time) []string {
	var out []string
	for _, w := range snap.Workspaces {
		if w.Host == "" && !w.IsDefault() && !w.ArchivedAt.IsZero() && !w.ArchivedAt.After(cutoff) {
			out = append(out, w.ID)
		}
	}
	return out
}

// purgeWorkspaces deletes the archived workspaces ids, once the purge left
// them empty. One its last session's purge took already is gone.
func purgeWorkspaces(c *client, out io.Writer, ids []string) error {
	n := 0
	for _, id := range ids {
		err := c.mutate(ipc.Mutation{Kind: ipc.MutWorkspacePurge, WorkspaceID: id}, nil)
		switch {
		case err == nil, hasCode(err, ipc.CodeNotFound):
			n++
		default:
			return err
		}
	}
	if n > 0 {
		fmt.Fprintf(out, "Deleted %d archived workspace(s).\n", n)
	}
	return nil
}
