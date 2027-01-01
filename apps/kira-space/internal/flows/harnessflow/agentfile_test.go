package harnessflow_test

import (
	"encoding/json"
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentcfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentctx"
)

// The byte cap the agent file pane mirrors: exactly the cap is valid, one byte more is a Problem
// and agents keep the last good file. Multi-byte text makes bytes and characters differ.
func TestAgentFileSizeCap(t *testing.T) {
	app := wireapp.New(t)

	cases := []struct {
		name string
		cap  int
		head string // valid text of the file's format, ending in a comment
		get  func() (state, error)
		save func(text, hash string) (state, error)
	}{
		{
			name: "context", cap: agentctx.MaxBytes, head: "é",
			get: func() (state, error) { return stateOf(app.W.AgentContextSvc.Get()) },
			save: func(text, hash string) (state, error) {
				return stateOf(app.W.AgentContextSvc.Save(agentctx.SaveArgs{Text: text, BaseHash: hash}))
			},
		},
		{
			name: "settings", cap: agentcfg.MaxBytes, head: "env:\n  A: b\n# é",
			get: func() (state, error) { return stateOf(app.W.AgentSettingsSvc.Get()) },
			save: func(text, hash string) (state, error) {
				return stateOf(app.W.AgentSettingsSvc.Save(agentcfg.SaveArgs{Text: text, BaseHash: hash}))
			},
		},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			cur, err := c.get()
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
			ok, err := c.save(atCap, cur.hash)
			if err != nil {
				t.Fatalf("Save at cap: %v", err)
			}
			if ok.problem != "" || !ok.exists {
				t.Fatalf("a %d byte file is valid, got problem %q exists %v", c.cap, ok.problem, ok.exists)
			}
			cur, err = c.get()
			if err != nil {
				t.Fatal(err)
			}
			over, err := c.save(pad(c.cap+1), cur.hash)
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

type state struct {
	maxBytes int
	hash     string
	problem  string
	exists   bool
	lastGood bool
}

// stateOf reads the fields both agent file views share, through their JSON shape.
func stateOf(view any, err error) (state, error) {
	var j struct {
		MaxBytes int    `json:"maxBytes"`
		Hash     string `json:"hash"`
		Problem  *struct {
			Message string `json:"message"`
		} `json:"problem"`
		Exists   bool `json:"exists"`
		LastGood bool `json:"lastGood"`
	}
	b, merr := json.Marshal(view)
	if merr == nil {
		merr = json.Unmarshal(b, &j)
	}
	if err == nil {
		err = merr
	}
	st := state{maxBytes: j.MaxBytes, hash: j.Hash, exists: j.Exists, lastGood: j.LastGood}
	if j.Problem != nil {
		st.problem = j.Problem.Message
	}
	return st, err
}
