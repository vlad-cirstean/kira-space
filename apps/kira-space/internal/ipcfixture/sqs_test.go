package ipcfixture

import (
	"context"
	"encoding/json"
	"fmt"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/sqs"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/testsupport"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tree"
)

func TestFixture_SQS(t *testing.T) {
	fixture := testsupport.StartSqs(t)
	app := NewApp(t)
	cfg := fixture.Config

	app.SeedConnection(t, cfg.ID, fieldsOf(cfg), cfg.Password)
	rec := NewRecorder(app)

	// --- connect -------------------------------------------------------------------------------
	list := rec.ConnectionsList(t)
	if len(list) != 1 || list[0].ID != cfg.ID {
		t.Fatalf("connections list = %+v, want exactly one row for %s", list, cfg.ID)
	}
	if states := rec.ConnectionsStates(t); len(states) != 0 {
		t.Fatalf("connections states = %+v, want none", states)
	}
	state := rec.ConnectionsConnect(t, cfg.ID)
	if state.ServerVersion == nil || *state.ServerVersion != "Amazon SQS" {
		t.Fatalf("serverVersion = %v, want Amazon SQS", state.ServerVersion)
	}

	rec.recordControl(channelOpsRecent, nil, []oplog.Record{})

	// --- tree: a flat queue list, no nested level under any queue -------------------------------
	root := rec.TreeChildren(t, cfg.ID, "", false)
	if root.Source != "server" {
		t.Fatalf("root children source = %q, want server", root.Source)
	}
	ordersQueueNode := nodeByName(root.Nodes, testsupport.SQSOrdersQueue)
	emptyQueueNode := nodeByName(root.Nodes, testsupport.SQSEmptyQueue)
	if ordersQueueNode == nil || emptyQueueNode == nil || nodeByName(root.Nodes, testsupport.SQSDrainQueue) == nil {
		t.Fatalf("expected %s/%s/%s queue nodes in %+v", testsupport.SQSOrdersQueue, testsupport.SQSEmptyQueue, testsupport.SQSDrainQueue, root.Nodes)
	}

	// --- open the orders queue: batch pagination never auto-loads -------------------------------
	pollReq := adapterhost.ReadRequestWire{
		OpID: "be-poll-orders", ConnectionID: cfg.ID, Path: ordersQueueNode.Path,
		PageSize: 100, Cursor: model.PageCursor{Mode: "offset", Offset: 0},
	}
	pollResp, err := app.Dispatcher.Read(context.Background(), WireRead(pollReq))
	if err != nil {
		t.Fatalf("poll orders queue: %v", err)
	}
	pollLogical, err := DecodePage(pollResp.Page)
	if err != nil {
		t.Fatalf("decode poll page: %v", err)
	}
	pollStream, ok := pollLogical.(LogicalStreamPage)
	if !ok || len(pollStream.Keys) == 0 || pollStream.VisibilityTimeoutSeconds == nil {
		t.Fatalf("expected a non-empty stream page with a visibility timeout, got %+v", pollLogical)
	}
	for i := range pollStream.Keys {
		k := fmt.Sprintf("msg-%d", i)
		pollStream.Keys[i] = &k
		ts := "2024-01-01T00:00:00.000Z"
		pollStream.Timestamps[i] = &ts
		if pollStream.Attrs[i] == nil {
			continue
		}
		var parsed map[string]any
		if err := json.Unmarshal([]byte(*pollStream.Attrs[i]), &parsed); err != nil {
			t.Fatalf("parse poll attrs %d: %v", i, err)
		}
		if _, ok := parsed["SentTimestamp"]; ok {
			parsed["SentTimestamp"] = "1700000000000"
		}
		if _, ok := parsed["ApproximateFirstReceiveTimestamp"]; ok {
			parsed["ApproximateFirstReceiveTimestamp"] = "1700000000000"
		}
		b, err := json.Marshal(parsed)
		if err != nil {
			t.Fatalf("marshal poll attrs %d: %v", i, err)
		}
		s := string(b)
		pollStream.Attrs[i] = &s
	}
	recordDataRead(rec, pollReq, pollStream, pollResp.Source)

	// A Poll click on the cell-editor-open scenario invalidates before reloading.
	rec.DataInvalidate(t, adapterhost.InvalidateRequestWire{ConnectionID: cfg.ID, Path: ordersQueueNode.Path})

	countReq := adapterhost.CountRequestWire{OpID: "be-count-empty", ConnectionID: cfg.ID, Path: emptyQueueNode.Path}
	rec.DataCount(t, countReq)

	// --- the orders queue's definition — an Attributes section, no console button --------------
	definitionResult, err := app.TreeSvc.Definition(bridge.TreeDescribeArgs{ConnectionID: cfg.ID, Path: ordersQueueNode.Path, Refresh: false, TabID: nil})
	if err != nil {
		t.Fatalf("orders queue definition: %v", err)
	}
	if len(definitionResult.Definition.Statements) == 0 {
		t.Fatalf("expected a non-empty definition statement")
	}
	frozenResult := tree.DefinitionResult{
		Definition: FreezeQueueTimestamps(FreezeDefinition(definitionResult.Definition)),
		Source:     definitionResult.Source,
	}
	rec.recordControl(channelTreeDefinition, bridge.TreeDescribeArgs{ConnectionID: cfg.ID, Path: ordersQueueNode.Path, Refresh: false, TabID: nil}, frozenResult)
	rec.recordControl(channelTreeDefinition, bridge.TreeDescribeArgs{ConnectionID: cfg.ID, Path: ordersQueueNode.Path, Refresh: true, TabID: nil}, frozenResult)

	if maybeWriteFixture(t, rec, "sqs") {
		return
	}
	assertMatchesCommittedJSONFixture(t, rec, "testdata/sqs.fixture.json")
}
