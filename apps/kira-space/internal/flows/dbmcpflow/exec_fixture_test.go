package dbmcpflow

import (
	"path/filepath"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// kubectlLevels lets the kubectl runs of these flows go unasked; the shipped default asks for reads.
var kubectlLevels = execcmd.Levels{Read: execcmd.Allow, Write: execcmd.Ask, Destructive: execcmd.Ask}

// execFixture adds a kubeconfig path to the fixture; the fake kubectl persona answers by scenario rule.
type execFixture struct {
	*fixture
	cfg  string
	sess *mcp.ClientSession
}

func newExecFixture(t *testing.T, opts ...flowharness.Opt) *execFixture {
	t.Helper()
	f := newFixture(t, opts...)
	k := &execFixture{fixture: f, cfg: filepath.Join(f.app.Home, "kubeconfig")}
	t.Setenv("KUBECONFIG", k.cfg)
	var err error
	k.sess, err = f.connect(t, f.token(t))
	if err != nil {
		t.Fatalf("connect with the helper token: %v", err)
	}
	t.Cleanup(func() { _ = k.sess.Close() })
	k.setDefaults(t, nil)
	return k
}

// setDefaults stores the kubectl flow defaults beside extra tool defaults.
func (f *fixture) setDefaults(t *testing.T, extra map[string]execcmd.Levels) {
	t.Helper()
	defaults := map[string]execcmd.Levels{"kubectl": kubectlLevels}
	for tool, l := range extra {
		defaults[tool] = l
	}
	if _, err := f.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecDefaults: &defaults}}}); err != nil {
		t.Fatal(err)
	}
}
