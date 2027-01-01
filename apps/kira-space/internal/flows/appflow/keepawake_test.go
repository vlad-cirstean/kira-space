package appflow_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appevent"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func TestKeepAwakeManualAndAgents(t *testing.T) {
	app := wireapp.New(t)
	hold := filepath.Join(t.TempDir(), "hold")
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: hold}}})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)

	mark := app.Events.Mark()
	if st := app.W.KeepAwake.SetManual(bridge.KeepAwakeSetManualArgs{Enabled: true}); !st.Manual || !st.Supported {
		t.Fatalf("SetManual(true) = %+v", st)
	}
	if !app.KeepAwake.Held() || !app.W.KeepAwake.Status().Manual {
		t.Fatal("manual toggle on does not hold the assertion")
	}
	app.Events.WaitAfter(t, mark, appevent.ChannelKeepAwake, nil, waitFor)
	if st := app.W.KeepAwake.SetManual(bridge.KeepAwakeSetManualArgs{Enabled: false}); st.Manual {
		t.Fatalf("SetManual(false) = %+v", st)
	}
	if app.KeepAwake.Held() {
		t.Fatal("manual toggle off leaves the assertion held")
	}

	// A running agent session counts only while the setting is on.
	app.StartAgent(t, "Fix login", rec.ID, "feat/api-work")
	testx.WaitUntil(t, waitFor, func() bool {
		raw, _ := os.ReadFile(filepath.Join(app.FakeDir, "api-1.args"))
		return len(raw) > 0
	})
	if app.KeepAwake.Held() {
		t.Fatal("a running agent holds the assertion with the setting off")
	}

	setAgentKeepAwake(t, app, true)
	testx.WaitUntil(t, waitFor, app.KeepAwake.Held)
	if st := app.W.KeepAwake.Status(); st.Manual {
		t.Fatalf("status = %+v, want the manual reason off while the agent reason holds", st)
	}
	// The manual reason keeps the assertion after the agent ends.
	app.W.KeepAwake.SetManual(bridge.KeepAwakeSetManualArgs{Enabled: true})

	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(app.W.Terminal.AgentSessions().Sessions) == 0 })
	if !app.KeepAwake.Held() {
		t.Fatal("assertion released with the manual reason still on")
	}
	app.W.KeepAwake.SetManual(bridge.KeepAwakeSetManualArgs{Enabled: false})
	testx.WaitUntil(t, waitFor, func() bool { return !app.KeepAwake.Held() })
}
