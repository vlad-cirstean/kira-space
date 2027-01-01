package dbmcpflow

import (
	"errors"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// exec runs statement over the data stream with opID, which may be empty or malformed.
func (f *fixture) exec(t *testing.T, opID, statement string) error {
	f.dataOnce.Do(func() { f.data = f.app.DataStream(t) })
	_, _, err := f.data.ExecuteOp(opID, f.connID, "", statement)
	return err
}

// Backend half of tests/ui/op-id-guard.spec.ts.
func TestOpIDGuard(t *testing.T) {
	f := newFixture(t)
	if _, err := f.app.W.Connections.Connect(bridge.ConnectionsIDArgs{ID: f.connID}); err != nil {
		t.Fatal(err)
	}

	for _, bad := range []string{"not-a-uuid", "0123\nforged log line", strings.Repeat("a", 37)} {
		err := f.exec(t, bad, "select 1")
		var ae *wirestream.DataError
		if !errors.As(err, &ae) || ae.Code != codeQuery || ae.Message != "The operation ID is not valid." {
			t.Fatalf("Execute(%q) = %v, want E_QUERY, operation id is not valid", bad, err)
		}
		if strings.Contains(err.Error(), strings.TrimSpace(bad)) {
			t.Fatalf("error echoes the id: %v", err)
		}
		if _, ok := f.opRow(t, bad); ok {
			t.Fatalf("op_log has a row for refused id %q", bad)
		}
		// Every cancellable call refuses the id; a gRPC describe is one.
		_, err = f.app.W.Grpc.Describe(ctx, bridge.GrpcDescribeArgs{DescriptorMode: "reflection", Target: "127.0.0.1:1", OpID: bad})
		if err == nil || !strings.Contains(err.Error(), "The operation ID is not valid.") {
			t.Fatalf("Cancellable(%q) accepted a malformed id", bad)
		}
		if ok, err := f.cancelOperation(t, bad); ok || err != nil {
			t.Fatalf("Cancel(%q) = %v, %v; want false, nil", bad, ok, err)
		}
	}

	// Reuse: the second op's history write fails; the first op's row stays intact.
	reused := ids.NewID()
	if err := f.exec(t, reused, "select 1 as first"); err != nil {
		t.Fatal(err)
	}
	f.waitStatus(t, reused, "ok")
	if err := f.exec(t, reused, "select 2 as second"); err != nil {
		t.Fatal(err)
	}
	sentinel := ids.NewID()
	if err := f.exec(t, sentinel, "select 3"); err != nil {
		t.Fatal(err)
	}
	f.waitStatus(t, sentinel, "ok")
	row, ok := f.opRow(t, reused)
	if !ok || row.Status != "ok" || row.Command == nil || !strings.Contains(*row.Command, "first") {
		t.Fatalf("reused op row = %+v, want the first op's row unchanged", row)
	}
	n := 0
	recent, err := f.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 50})
	if err != nil {
		t.Fatal(err)
	}
	for _, r := range recent {
		if r.ID == reused {
			n++
		}
	}
	if n != 1 {
		t.Fatalf("op_log has %d rows for the reused id, want 1", n)
	}
	f.app.Contract(t, "op-id-guard", "OpsService.Recent", []oplog.Record{row}, flowtest.Mask("startedAt", "durationMs", "connectionId"))

	// Early cancel still works for a UUID.
	early := ids.NewID()
	if ok, err := f.cancelOperation(t, early); ok || err != nil {
		t.Fatalf("early Cancel = %v, %v", ok, err)
	}
	err = f.exec(t, early, "select 1")
	var ae *wirestream.DataError
	if !errors.As(err, &ae) || ae.Code != codeCancelled {
		t.Fatalf("Run after early cancel = %v, want E_CANCELLED", err)
	}
}
