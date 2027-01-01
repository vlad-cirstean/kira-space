package dbmcp

import (
	"context"
	"errors"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mask"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// fakeConnsMutable is a ConnectionsReader whose modes change mid-test, like a user flipping the MCP
// tab.
type fakeConnsMutable struct {
	mu      sync.Mutex
	summary model.ConnectionSummary
}

func (f *fakeConnsMutable) List() ([]model.ConnectionSummary, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	return []model.ConnectionSummary{f.summary}, nil
}

func (f *fakeConnsMutable) StateOf(string) model.ConnectionState {
	return model.ConnectionState{Status: "connected"}
}

func (f *fakeConnsMutable) ConnectContext(context.Context, string) (model.ConnectionState, error) {
	return model.ConnectionState{Status: "connected"}, nil
}

func (f *fakeConnsMutable) setWriteMode(mode string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.summary.McpWriteMode = mode
}

func (f *fakeConnsMutable) setReadMode(mode string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.summary.McpReadMode = mode
}

// fakeQueryRunner classifies as a fixed class and counts executions; the test checks whether
// Execute runs.
type fakeQueryRunner struct {
	class    adapters.OpClass
	executed atomic.Int32
	// lane counts ExecuteRead calls (the read lane); main counts Execute calls.
	lane atomic.Int32
	main atomic.Int32
	// err fails every execution.
	err error
}

func (f *fakeQueryRunner) ClassifyStatement(context.Context, string, string) (adapters.OpClass, error) {
	return f.class, nil
}

func (f *fakeQueryRunner) Execute(context.Context, adapterhost.ExecuteRequestWire) (adapterhost.ExecuteResponse, error) {
	f.executed.Add(1)
	f.main.Add(1)
	return adapterhost.ExecuteResponse{}, f.err
}

func (f *fakeQueryRunner) Browse(context.Context, adapterhost.BrowseRequest) (page.Page, error) {
	f.executed.Add(1)
	f.lane.Add(1)
	return nil, nil
}

func (f *fakeQueryRunner) BrowseCount(context.Context, adapterhost.BrowseCountRequest) (adapters.CountResult, error) {
	f.executed.Add(1)
	f.lane.Add(1)
	return adapters.CountResult{}, nil
}

func (f *fakeQueryRunner) ExecuteRead(context.Context, adapterhost.ExecuteRequestWire) (adapterhost.ExecuteResponse, error) {
	f.executed.Add(1)
	f.lane.Add(1)
	return adapterhost.ExecuteResponse{}, nil
}

type fakeColumnReviewNone struct{}

func (fakeColumnReviewNone) For(context.Context, model.ConnectionSummary) maskreview.Withheld {
	return maskreview.Withheld{}
}
func (fakeColumnReviewNone) Recheck(context.Context, model.ConnectionSummary) maskreview.Withheld {
	return maskreview.Withheld{}
}
func (fakeColumnReviewNone) Cached(string) (maskreview.Withheld, bool) {
	return maskreview.Withheld{}, false
}
func (fakeColumnReviewNone) MarkStale(string) {}

type staleRecorder struct {
	fakeColumnReviewNone
	stale atomic.Int32
}

func (r *staleRecorder) MarkStale(string) { r.stale.Add(1) }

// A failed script can have committed its first statements, so the column check is stale too.
func TestRunQueryMarksColumnCheckStaleAfterFailedWrite(t *testing.T) {
	conns := &fakeConnsMutable{summary: model.ConnectionSummary{
		ID: "c1", Name: "conn", Kind: "sqlite", McpEnabled: true,
		McpReadMode: "allow", McpWriteMode: "allow", McpDdlMode: "allow",
	}}
	review := &staleRecorder{}
	s := &Server{cfg: Config{
		Conns: conns, Query: &fakeQueryRunner{class: adapters.ClassDDL, err: errors.New("second statement failed")},
		Approvals: NewApprovalBroker(time.Now, &approvalRecorder{}), MaskRules: fakeMaskRulesNone{}, ColumnReview: review,
		ExplainThreshold: func() int { return 1000 },
		PreviewResponses: func() bool { return false },
	}}
	args := runQueryArgs{ConnectionID: "c1", SQL: "ALTER TABLE t ADD ssn text; SELECT bad", Mode: modeDDL}
	if res, _, err := s.runQuery(context.Background(), nil, args); err == nil && (res == nil || !res.IsError) {
		t.Fatal("the failing ddl reported success")
	}
	if review.stale.Load() == 0 {
		t.Fatal("column check not marked stale after a failed ddl")
	}
}

func TestHeldResultWithheldOnceModeDenies(t *testing.T) {
	conns := &fakeConnsMutable{summary: model.ConnectionSummary{
		ID: "c1", Name: "conn", Kind: "sqlite", McpEnabled: true, McpReadMode: "allow",
	}}
	s := &Server{cfg: Config{Conns: conns}}
	rv := queryResolution{summary: conns.summary, mode: modeRead, class: adapters.ClassRead}
	args := runQueryArgs{ConnectionID: "c1"}
	if msg := s.recheckHeld(context.Background(), rv, args, maskset{}); msg != "" {
		t.Fatalf("allowed read withheld: %q", msg)
	}
	conns.setReadMode("deny")
	if msg := s.recheckHeld(context.Background(), rv, args, maskset{}); !strings.Contains(msg, "no longer allows read") {
		t.Fatalf("denied read released: %q", msg)
	}
}

type fakeMaskRulesNone struct{}

func (fakeMaskRulesNone) MaskSetFor(string) (mask.Set, error)   { return mask.Set{}, nil }
func (fakeMaskRulesNone) List(string) ([]model.MaskRule, error) { return nil, nil }

// Verdict resolves before Request's wait (up to 2 minutes): tightening write to deny mid-wait must
// still stop the statement.
func TestRunQueryRefusesApprovedWriteAfterPermissionRevokedMidWait(t *testing.T) {
	conns := &fakeConnsMutable{summary: model.ConnectionSummary{
		ID: "c1", Name: "conn", Kind: "sqlite", McpEnabled: true,
		McpReadMode: "deny", McpWriteMode: "prompt", McpDdlMode: "deny",
	}}
	qr := &fakeQueryRunner{class: adapters.ClassWrite}
	approvals := NewApprovalBroker(time.Now, &approvalRecorder{})
	s := &Server{cfg: Config{
		Conns: conns, Query: qr, Approvals: approvals, MaskRules: fakeMaskRulesNone{}, ColumnReview: fakeColumnReviewNone{},
		ExplainThreshold: func() int { return 1000 },
		PreviewResponses: func() bool { return false },
	}}

	type outcome struct {
		errText string
		isErr   bool
	}
	resCh := make(chan outcome, 1)
	go func() {
		res, _, _ := s.runQuery(context.Background(), nil, runQueryArgs{ConnectionID: "c1", SQL: "UPDATE t SET x = 1", Mode: modeWrite})
		if res == nil || !res.IsError || len(res.Content) == 0 {
			resCh <- outcome{isErr: res != nil && res.IsError}
			return
		}
		text := ""
		if tc, ok := res.Content[0].(*mcp.TextContent); ok {
			text = tc.Text
		}
		resCh <- outcome{errText: text, isErr: true}
	}()

	// React to the prompt like a user: tighten the mode before answering.
	deadline := time.After(2 * time.Second)
	var requestID string
	for requestID == "" {
		select {
		case <-deadline:
			t.Fatal("run_query never raised an approval request")
		default:
		}
		if items := listed(approvals); len(items) > 0 {
			requestID = strings.TrimPrefix(items[0].ID, items[0].Kind+":")
		} else {
			time.Sleep(time.Millisecond)
		}
	}
	conns.setWriteMode("deny")
	if got := approvals.Approve(requestID); got != ApprovalActionResolved {
		t.Fatalf("Approve: got %v", got)
	}

	select {
	case out := <-resCh:
		if !out.isErr {
			t.Fatal("runQuery succeeded after the write mode was revoked mid-approval, want a refusal")
		}
		if !strings.Contains(out.errText, "now denies") {
			t.Fatalf("error text = %q, want it to mention the permissions now denying the statement", out.errText)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("runQuery never returned after Approve")
	}

	if n := qr.executed.Load(); n != 0 {
		t.Fatalf("Execute was called %d times, want 0 — the statement must never run once permissions were revoked", n)
	}
}

// The declared mode picks the connection: read uses the read lane whatever the write permission,
// write the main connection.
func TestRunQueryModePicksConnection(t *testing.T) {
	for _, tc := range []struct {
		mode       string
		class      adapters.OpClass
		lane, main int32
	}{
		{modeRead, adapters.ClassRead, 1, 0},
		{modeWrite, adapters.ClassWrite, 0, 1},
		{modeWrite, adapters.ClassRead, 0, 1},
	} {
		conns := &fakeConnsMutable{summary: model.ConnectionSummary{
			ID: "c1", Name: "conn", Kind: "sqlite", McpEnabled: true,
			McpReadMode: "allow", McpWriteMode: "allow", McpDdlMode: "deny",
		}}
		qr := &fakeQueryRunner{class: tc.class}
		s := &Server{cfg: Config{
			Conns: conns, Query: qr, Approvals: NewApprovalBroker(time.Now, &approvalRecorder{}), MaskRules: fakeMaskRulesNone{}, ColumnReview: fakeColumnReviewNone{},
			ExplainThreshold: func() int { return 1000 },
			PreviewResponses: func() bool { return false },
		}}
		if _, _, err := s.runQuery(context.Background(), nil, runQueryArgs{ConnectionID: "c1", SQL: "SELECT 1", Mode: tc.mode}); err != nil {
			t.Fatalf("mode=%s class=%s: %v", tc.mode, tc.class, err)
		}
		if qr.lane.Load() != tc.lane || qr.main.Load() != tc.main {
			t.Errorf("mode=%s class=%s: lane=%d main=%d, want %d/%d", tc.mode, tc.class, qr.lane.Load(), qr.main.Load(), tc.lane, tc.main)
		}
	}
}
