package cli

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"strings"
	"time"

	"github.com/spf13/cobra"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/transcript"
)

// `acmd transcript`: what a session's agent did, from its transcript.

// followEvery is how often --follow asks for what's new.
var followEvery = time.Second

func newTranscriptCmd() *cobra.Command {
	var follow, full bool
	var last int
	var agent string
	cmd := &cobra.Command{
		Use:   "transcript <id> [--agent <sub-agent id>]",
		Short: "Print what a session's agent did: your prompts, its replies and the tools it ran",
		Long: "Prints a session's transcript, oldest first: your prompts, the agent's replies, and one line for\n" +
			"each tool it ran. --full adds each tool's input and what it returned. --lines keeps the last\n" +
			"entries only. --follow keeps printing as the session runs, until you stop it. With --json, it\n" +
			"prints the daemon's answer, all of each entry, on one line; --follow adds one line for each answer\n" +
			"with new entries. Claude and Antigravity sessions, here or on a Remote host.\n\n" +
			"A tool line that started a sub-agent (Claude's Agent tool) ends with the sub-agent's id. --agent\n" +
			"prints that sub-agent's transcript instead. acmd find --agents finds one by what it was asked.",
		Example: "  acmd transcript <id>\n  acmd transcript <id> --lines 20 --follow\n  acmd transcript <id> --full --json\n" +
			"  acmd transcript <id> --agent <sub-agent id>",
		Args: cobra.ExactArgs(1),
		RunE: func(cmd *cobra.Command, args []string) error {
			if last < 0 {
				return fmt.Errorf("--lines is how many entries to print, not %d", last)
			}
			ctx := cmd.Context()
			if !follow {
				var cancel context.CancelFunc
				ctx, cancel = context.WithTimeout(ctx, 30*time.Second)
				defer cancel()
			}
			c, err := connect(ctx)
			if err != nil {
				return err
			}
			defer c.close()
			snap, err := c.snapshot()
			if err != nil {
				return err
			}
			s, err := resolveSession(snap, args[0])
			if err != nil {
				return err
			}
			p := transcriptPrinter{out: cmd.OutOrStdout(), full: full, json: jsonOut, agent: agentTitle(s)}
			if agent != "" {
				p.agent = "Sub-agent"
			}
			if jsonOut {
				p.out = jsonWriter(cmd)
			}
			req := ipc.TranscriptRequest{Host: s.Host, ID: s.ID, Agent: agent}
			got, err := readTranscript(c, req, last)
			if err != nil {
				return err
			}
			if err := p.answer(got); err != nil {
				return err
			}
			if !follow {
				return nil
			}
			for {
				select {
				case <-cmd.Context().Done():
					return nil
				case <-time.After(followEvery):
				}
				end := got.End
				var next ipc.Transcript
				if err := c.call(ipc.OpSessionTranscript, ipc.TranscriptRequest{Host: s.Host, ID: s.ID, Agent: agent, After: &end}, &next); err != nil {
					if cmd.Context().Err() != nil {
						return nil
					}
					return err
				}
				if next.Conversation != got.Conversation { // a new conversation: from its start
					if !p.json {
						if err := p.note("A new conversation"); err != nil {
							return err
						}
					}
					if next, err = readTranscript(c, req, 0); err != nil {
						return err
					}
					if err := p.answer(next); err != nil {
						return err
					}
				} else if len(next.Entries) > 0 {
					if err := p.answer(next); err != nil {
						return err
					}
				}
				got = next
			}
		},
	}
	cmd.Flags().BoolVarP(&follow, "follow", "f", false, "keep printing as the session runs")
	cmd.Flags().BoolVar(&full, "full", false, "print each tool's input and what it returned")
	cmd.Flags().IntVarP(&last, "lines", "n", 0, "only the last this many entries (0: all)")
	cmd.Flags().StringVar(&agent, "agent", "", "a sub-agent's id: its transcript instead")
	return cmd
}

// readTranscript is the last entries of a transcript, or all of them with
// last 0, oldest first. End is the transcript's end.
func readTranscript(c *client, req ipc.TranscriptRequest, last int) (ipc.Transcript, error) {
	var out ipc.Transcript
	for first := true; first || req.Cursor != ""; first = false {
		req.Limit = ipc.PageMax
		if last > 0 {
			req.Limit = min(ipc.PageMax, last-len(out.Entries))
		}
		var page ipc.Transcript
		if err := c.call(ipc.OpSessionTranscript, req, &page); err != nil {
			return ipc.Transcript{}, err
		}
		if first {
			out = page
		} else {
			out.Entries = append(page.Entries, out.Entries...)
		}
		req.Cursor = page.NextCursor
		if last > 0 && len(out.Entries) >= last {
			break
		}
	}
	return out, nil
}

// agentTitle is what the printer calls s's agent.
func agentTitle(s *core.Session) string {
	if a := s.Agent(); a == core.AgentClaude || a == core.AgentAntigravity {
		return core.KindTitle(a)
	}
	return "Agent"
}

// transcriptPrinter prints entries as lines: what you and the agent wrote,
// and a line for each tool.
type transcriptPrinter struct {
	out   io.Writer
	full  bool
	json  bool
	agent string
	// subagents are the sub-agents by the Agent call that started each.
	subagents map[string]core.Subagent
}

// answer prints an answer: as JSON on one line, or its entries.
func (p *transcriptPrinter) answer(t ipc.Transcript) error {
	if len(t.Subagents) > 0 {
		p.subagents = make(map[string]core.Subagent, len(t.Subagents))
		for _, a := range t.Subagents {
			if a.ToolID != "" {
				p.subagents[a.ToolID] = a
			}
		}
	}
	if p.json {
		b, err := json.Marshal(t)
		if err != nil {
			return err
		}
		_, err = fmt.Fprintf(p.out, "%s\n", b)
		return err
	}
	for _, e := range t.Entries {
		if err := p.entry(e); err != nil {
			return err
		}
	}
	return nil
}

func (p transcriptPrinter) entry(e transcript.Entry) error {
	var s string
	switch e.Kind {
	case transcript.KindPrompt:
		s = "\nYou: " + e.Text + "\n"
	case transcript.KindReply:
		s = "\n" + p.agent + ": " + e.Text + "\n"
	case transcript.KindTool:
		s = "  › " + e.Tool
		if e.Summary != "" {
			s += ": " + e.Summary
		}
		if a, ok := p.subagents[e.ToolID]; ok {
			s += "  [sub-agent " + a.ID + ", " + a.Status + "]"
		}
		s += "\n"
		if p.full && e.Input != "" {
			s += indentLines(e.Input, "      ") + "\n"
		}
	case transcript.KindResult:
		switch {
		case p.full:
			mark := "      → "
			if e.Error {
				mark = "      ✗ "
			}
			s = mark + strings.TrimLeft(indentLines(e.Text, "        "), " ") + "\n"
		case e.Error:
			first, _, _ := strings.Cut(strings.TrimSpace(e.Text), "\n")
			s = "    ✗ " + first + "\n"
		default:
			return nil
		}
	case transcript.KindNote:
		s = "  — " + e.Text + "\n"
	default:
		return nil // a kind from a newer acmd
	}
	if e.Cut {
		s += "  (cut: it was longer)\n"
	}
	_, err := io.WriteString(p.out, s)
	return err
}

func (p transcriptPrinter) note(text string) error {
	return p.entry(transcript.Entry{Kind: transcript.KindNote, Text: text})
}

// indentLines is s with prefix before each line.
func indentLines(s, prefix string) string {
	lines := strings.Split(strings.TrimRight(s, "\n"), "\n")
	for i, l := range lines {
		lines[i] = prefix + l
	}
	return strings.Join(lines, "\n")
}
