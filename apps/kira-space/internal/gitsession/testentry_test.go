package gitsession

import (
	"context"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

type testEntryOpts struct {
	runner gitclient.Runner // nil means gitclient.NewExecRunner()
	store  *gitreview.Store // wired as registry.Review when non-nil (incremental_test.go)
	opLog  *oplog.Log       // wired as registry.OpLog when non-nil (oplog_test.go)
}

func newTestEntry(t *testing.T, connID ConnID, repoDir string, opts testEntryOpts) (*Conn, *RepoEntry) {
	t.Helper()
	runner := opts.runner
	if runner == nil {
		runner = gitclient.NewExecRunner()
	}
	if opts.opLog != nil {
		runner = oplog.NewRecordingRunner(runner, opts.opLog)
	}
	registry := NewRegistry(runner)
	if opts.store != nil {
		registry.Review = opts.store
	}
	registry.OpLog = opts.opLog
	t.Cleanup(registry.Close)

	conn := NewConn(connID, "test-client", "test-client-label", nil)
	summary, err := conn.Open(context.Background(), registry, "git", repoDir)
	if err != nil {
		t.Fatalf("conn.Open: %v", err)
	}
	t.Cleanup(conn.Close)

	entry, ok := conn.Entry(summary.RepoID)
	if !ok {
		t.Fatal("conn.Entry: not held after Open")
	}
	return conn, entry
}
