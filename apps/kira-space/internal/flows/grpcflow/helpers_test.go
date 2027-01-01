package grpcflow

import (
	"context"
	"encoding/json"
	"errors"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/grpcclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

const (
	flowSvc = "kira.flow.v1.Flow"
	window  = "w1"
)

var (
	ctx = context.Background()
)

func newOp() string { return ids.NewID() }

func describeArgs(addr string) bridge.GrpcDescribeArgs {
	return bridge.GrpcDescribeArgs{DescriptorMode: "reflection", Target: addr}
}

func callArgs(addr, method, msg string) bridge.GrpcCallArgs {
	return bridge.GrpcCallArgs{
		OpID: newOp(), TabID: "tab-1", WindowKey: window, DescriptorMode: "reflection",
		Target: addr, Service: flowSvc, Method: method, MessageJSON: msg,
	}
}

func call(t *testing.T, app *wireapp.App, args bridge.GrpcCallArgs) grpcclient.CallResult {
	t.Helper()
	res, err := app.W.Grpc.Call(ctx, args)
	if err != nil {
		t.Fatalf("Call %s: %v", args.Method, err)
	}
	return res
}

func ipcErr(t *testing.T, err error) *ipcerr.Error {
	t.Helper()
	if err == nil {
		t.Fatal("want an error, got none")
	}
	var ie *ipcerr.Error
	if !errors.As(err, &ie) {
		t.Fatalf("error %T is not an ipcerr.Error: %v", err, err)
	}
	return ie
}

func describe(t *testing.T, app *wireapp.App, args bridge.GrpcDescribeArgs) grpcclient.Schema {
	t.Helper()
	s, err := app.W.Grpc.Describe(ctx, args)
	if err != nil {
		t.Fatalf("Describe %s: %v", args.Target, err)
	}
	return s
}

func findMethod(t *testing.T, s grpcclient.Schema, name string) (grpcclient.Method, bool) {
	t.Helper()
	for _, svc := range s.Services {
		if svc.Name != "Flow" {
			continue
		}
		if svc.FullName != flowSvc {
			t.Fatalf("service FullName = %q, want %q (the UI calls by it)", svc.FullName, flowSvc)
		}
		for _, m := range svc.Methods {
			if m.Name == name {
				return m, true
			}
		}
	}
	return grpcclient.Method{}, false
}

// callEvents decodes every kira:grpc:call event recorded after mark.
func callEvents(t *testing.T, app *wireapp.App, mark int) []bridge.GrpcCallEvent {
	t.Helper()
	var out []bridge.GrpcCallEvent
	for _, ev := range app.Events.Since(mark, bridge.ChannelGrpcCall) {
		if ev.Window != window {
			t.Errorf("grpc event aimed at window %q, want %q", ev.Window, window)
		}
		var d bridge.GrpcCallEvent
		ev.Decode(t, &d)
		out = append(out, d)
	}
	return out
}

func history(t *testing.T, app *wireapp.App, tab string) []model.GrpcCallHistoryEntry {
	t.Helper()
	rows, err := app.W.GrpcHistory.List(bridge.GrpcHistoryScopeArgs{TabID: tab})
	if err != nil {
		t.Fatal(err)
	}
	return rows
}

func pairValue(pairs []grpcclient.MetaPair, name string) string {
	for _, p := range pairs {
		if p.Name == name {
			return p.Value
		}
	}
	return ""
}

func secretVars(t *testing.T, app *wireapp.App, vars map[string]string) (collectionID, envID string) {
	t.Helper()
	col := app.SeedCollection(t, "grpc")
	seeded := make([]wireapp.APIVar, 0, len(vars))
	for name, value := range vars {
		seeded = append(seeded, wireapp.APIVar{Name: name, Value: value, Secret: true})
	}
	env := app.SeedEnvironment(t, "dev", seeded...)
	return col.ID, env.ID
}

func mustJSON(t *testing.T, v any) string {
	t.Helper()
	b, err := json.Marshal(v)
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}
