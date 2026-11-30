package cli

import (
	"encoding/json"
	"fmt"

	"github.com/spf13/cobra"

	"github.com/brettmostert/agent-command/internal/releasenotes"
)

// acmd release-notes prints the release notes built into acmd, from
// CHANGELOG.md. The macOS app's build writes them with --json.
func newReleaseNotesCmd() *cobra.Command {
	var since string
	cmd := &cobra.Command{
		Use:   "release-notes",
		Short: "Print the release notes: what changed in each version, newest first",
		Long: "Print the release notes: what changed in each version, newest first, with a link to each change's PR.\n" +
			"A breaking release says what to expect first. --since X.Y.Z prints only the versions after it.",
		Args: cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error {
			if since != "" && !releasenotes.Plain(since) {
				return usageError{fmt.Errorf("--since takes a version, X.Y.Z: %q", since)}
			}
			all, err := releasenotes.All()
			if err != nil {
				return err
			}
			releases := releasenotes.Since(all, since)
			if jsonOut {
				b, err := json.Marshal(releases)
				if err != nil {
					return err
				}
				_, err = fmt.Fprintln(jsonWriter(cmd), string(b))
				return err
			}
			if len(releases) == 0 {
				_, err = fmt.Fprintf(cmd.OutOrStdout(), "No release after %s.\n", since)
				return err
			}
			_, err = fmt.Fprint(cmd.OutOrStdout(), releasenotes.Text(releases))
			return err
		},
	}
	cmd.Flags().StringVar(&since, "since", "", "print only the versions after this one (X.Y.Z)")
	return cmd
}
