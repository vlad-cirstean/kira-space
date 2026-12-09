package runnertest

import (
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/journal"
)

// AddEnv joins the daemon's own base environment, or an explicit Env, and wins over both.
func TestSpawnAddEnv(t *testing.T) {
	Leaks(t)
	state := t.TempDir()
	InProcess(t, state, nil)
	c := NewClient(t, Unix(state), &MemStore{}, nil)

	run := func(id string, env []string) string {
		spec := PipeSpec(id, `echo "$KIRA_ADD:$KIRA_BASE"`)
		spec.Env, spec.AddEnv = env, []string{"KIRA_ADD=added", "KIRA_BASE=over"}
		if _, err := c.Start(t.Context(), spec); err != nil {
			t.Fatal(err)
		}
		led := &Ledger{}
		s, err := c.Open(id, led)
		if err != nil {
			t.Fatal(err)
		}
		WaitFor(t, 20*time.Second, "exit", func() bool {
			select {
			case <-s.Done():
				return true
			default:
				return false
			}
		})
		return strings.Join(led.Texts(journal.KindLine), "\n")
	}
	for name, env := range map[string][]string{"base": nil, "explicit": {"KIRA_BASE=old"}} {
		if got := run("env-"+name, env); !strings.Contains(got, "added:over") {
			t.Errorf("%s: output %q lacks added:over", name, got)
		}
	}
}
