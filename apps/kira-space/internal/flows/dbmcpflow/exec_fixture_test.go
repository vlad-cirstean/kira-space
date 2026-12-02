package dbmcpflow

import (
	"path/filepath"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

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
	return k
}
