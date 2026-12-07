package harnessflow_test

import (
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentcfg"
	"github.com/kirathecat/kira-studio/internal/agentctx"
)

// The byte cap the agent file pane mirrors: exactly the cap is valid, one byte more is a Problem
// and agents keep the last good file. Multi-byte text makes bytes and characters differ.
func TestAgentFileSizeCap(t *testing.T) {
	app := flowharness.New(t)

	type state struct {
		maxBytes int
		problem  string
		exists   bool
		lastGood bool
	}
	cases := []struct {
		name string
		cap  int
		head string // valid text of the file's format, ending in a comment
		get  func() (state, string, error)
		save func(text, hash string) (state, error)
	}{
		{
			name: "context", cap: agentctx.MaxBytes, head: "é",
			get: func() (state, string, error) {
				v, err := app.W.AgentContextSvc.Get()
				return state{maxBytes: v.MaxBytes}, v.Hash, err
			},
			save: func(text, hash string) (state, error) {
				v, err := app.W.AgentContextSvc.Save(agentctx.SaveArgs{Text: text, BaseHash: hash})
				return state{maxBytes: v.MaxBytes, problem: msg(v.Problem != nil, func() string { return v.Problem.Message }), exists: v.Exists, lastGood: v.LastGood}, err
			},
		},
		{
			name: "settings", cap: agentcfg.MaxBytes, head: "env:\n  A: b\n# é",
			get: func() (state, string, error) {
				v, err := app.W.AgentSettingsSvc.Get()
				return state{maxBytes: v.MaxBytes}, v.Hash, err
			},
			save: func(text, hash string) (state, error) {
				v, err := app.W.AgentSettingsSvc.Save(agentcfg.SaveArgs{Text: text, BaseHash: hash})
				return state{maxBytes: v.MaxBytes, problem: msg(v.Problem != nil, func() string { return v.Problem.Message }), exists: v.Exists, lastGood: v.LastGood}, err
			},
		},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			cur, hash, err := c.get()
			if err != nil {
				t.Fatal(err)
			}
			if cur.maxBytes != c.cap {
				t.Fatalf("View.MaxBytes = %d, want %d", cur.maxBytes, c.cap)
			}
			pad := func(n int) string {
				return c.head + strings.Repeat("a", n-len(c.head)-1) + "\n"
			}
			atCap := pad(c.cap)
			if len(atCap) != c.cap || len([]rune(atCap)) >= c.cap {
				t.Fatalf("fixture is %d bytes and %d chars, want %d bytes and fewer chars", len(atCap), len([]rune(atCap)), c.cap)
			}
			ok, err := c.save(atCap, hash)
			if err != nil {
				t.Fatalf("Save at cap: %v", err)
			}
			if ok.problem != "" || !ok.exists {
				t.Fatalf("a %d byte file is valid, got problem %q exists %v", c.cap, ok.problem, ok.exists)
			}
			_, hash, err = c.get()
			if err != nil {
				t.Fatal(err)
			}
			over, err := c.save(pad(c.cap+1), hash)
			if err != nil {
				t.Fatalf("Save over cap: %v", err)
			}
			if !strings.Contains(over.problem, strconv.Itoa(c.cap)) {
				t.Fatalf("problem %q does not name the cap %d", over.problem, c.cap)
			}
			if !over.lastGood || !over.exists {
				t.Fatalf("over-cap file: lastGood %v exists %v, want both true", over.lastGood, over.exists)
			}
		})
	}
}

func msg(has bool, f func() string) string {
	if !has {
		return ""
	}
	return f()
}
