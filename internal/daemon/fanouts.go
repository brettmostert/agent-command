package daemon

import (
	"context"
	"slices"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/store"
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
