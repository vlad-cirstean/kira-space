package wirerecord

import (
	"context"
	"encoding/json"
	"errors"
	"log/slog"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/enginecache"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/graphplane"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/reporoot"
	"github.com/kirathecat/kira-studio/internal/jsonx"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// TestRecordedRequestsDecodeStrictly passes every value the UI sends into Go through the strict
// decoder. kira-wire checks that Rust encodes each back to the same JSON, so together the two prove
// that Go accepts what Rust sends.
func TestRecordedRequestsDecodeStrictly(t *testing.T) {
	root := reporoot.Dir(t)
	read := func(name string) map[string]map[string]json.RawMessage {
		f := map[string]map[string]json.RawMessage{}
		for message, directions := range readFile(t, filepath.Join(root, recordedDir, name)) {
			f[message] = map[string]json.RawMessage{}
			for dir, v := range directions {
				b, err := json.Marshal(v)
				if err != nil {
					t.Fatal(err)
				}
				f[message][dir] = b
			}
		}
		return f
	}
	check := func(message, dir string, data json.RawMessage, into reflect.Type) {
		if err := jsonx.Strict(data, reflect.New(into).Interface()); err != nil {
			t.Errorf("%s %s: %v\nrecord again: %s", message, dir, err, recordCmd)
		}
	}

	// Go reads what the core asks and what it answers.
	doors := read(doorsFile)
	for _, r := range in.Rows() {
		if carries(r.Args) {
			check(r.Name, dirArgs, doors[r.Name][dirArgs], r.Args)
		}
	}
	for _, r := range out.Rows() {
		if r.Result != nil && carries(r.Result) {
			check(r.Name, dirResult, doors[r.Name][dirResult], r.Result)
		}
	}

	methods := boundServices()
	files := map[string]map[string]map[string]json.RawMessage{}
	for _, m := range methods {
		if len(m.Params) == 0 {
			continue
		}
		name := m.FullName()
		file := serviceFile(name)
		if files[file] == nil {
			files[file] = read(file)
		}
		var args []json.RawMessage
		if err := json.Unmarshal(files[file][name][dirArgs], &args); err != nil || len(args) != len(m.Params) {
			t.Errorf("%s %s: want %d recorded arguments, got %d\nrecord again: %s", name, dirArgs, len(m.Params), len(args), recordCmd)
			continue
		}
		for i, arg := range args {
			check(name, dirArgs, arg, m.Params[i])
		}
	}

	host := read(hostFile)
	for _, m := range hostcall.Methods {
		if carries(reflect.TypeOf(m.Result)) {
			check(m.Name, dirResult, host[m.Name][dirResult], reflect.TypeOf(m.Result))
		}
	}
	for _, v := range []any{hostcall.WindowState{}, hostcall.CloseAnswer{}, hostcall.OsEvent{}} {
		name := "hostcall." + reflect.TypeOf(v).Name()
		check(name, dirToGo, host[name][dirToGo], reflect.TypeOf(v))
	}

	streams := read(streamsFile)
	for _, v := range []any{
		adapterhost.ReadRequestWire{}, adapterhost.CountRequestWire{}, adapterhost.InvalidateRequestWire{},
		adapterhost.PreviewRequestWire{}, adapterhost.MutateRequestWire{}, adapterhost.ExecuteRequestWire{},
		adapterhost.ObjectDownloadRequestWire{}, gitrpc.GraphStreamParams{},
	} {
		rt := reflect.TypeOf(v)
		pkg := rt.PkgPath()[strings.LastIndexByte(rt.PkgPath(), '/')+1:]
		name := pkg + "." + rt.Name()
		check(name, dirToGo, streams[name][dirToGo], rt)
	}
	checkEngineEnvelope(t, streams["adapterhost.requestFrame"][dirToGo])
	checkGraphEnvelope(t, streams["graphplane.inFrame"][dirToGo])
}

// checkEngineEnvelope runs the recorded frame through the router's own strict decoding, as a ping:
// the envelope type is private, and each operation's payload is checked above.
func checkEngineEnvelope(t *testing.T, recorded json.RawMessage) {
	t.Helper()
	var frame map[string]any
	if err := json.Unmarshal(recorded, &frame); err != nil {
		t.Fatalf("adapterhost.requestFrame: %v", err)
	}
	frame["op"], frame["payload"] = "ping", nil
	b, err := json.Marshal(frame)
	if err != nil {
		t.Fatal(err)
	}
	var refused []string
	router := adapterhost.NewRouter(adapters.Deps{Log: func(level, message string) {
		if level == "error" {
			refused = append(refused, message)
		}
	}}, enginecache.NewCache(enginecache.DefaultPageBudgetBytes, nil))
	session, detach := router.AttachStream(closedConn{})
	defer detach()
	session.RequireKnownFields()
	router.HandleDataFrame(session, b)
	if len(refused) > 0 {
		t.Errorf("adapterhost.requestFrame %s: %s\nrecord again: %s", dirToGo, refused, recordCmd)
	}
}

// checkGraphEnvelope serves the recorded frame on a strict graph plane, which logs what it refuses.
func checkGraphEnvelope(t *testing.T, recorded json.RawMessage) {
	t.Helper()
	var log strings.Builder
	old := slog.Default()
	slog.SetDefault(slog.New(slog.NewTextHandler(&log, &slog.HandlerOptions{Level: slog.LevelError})))
	defer slog.SetDefault(old)
	open := func(context.Context, string, json.RawMessage, func(any, []byte) error) error { return nil }
	graphplane.Serve(context.Background(), &oneFrameConn{frame: recorded}, open, 0, true)
	if log.Len() > 0 {
		t.Errorf("graphplane.inFrame %s: %s\nrecord again: %s", dirToGo, log.String(), recordCmd)
	}
}

var errClosed = errors.New("closed")

type closedConn struct{}

func (closedConn) Send([]byte) error        { return nil }
func (closedConn) Receive() ([]byte, error) { return nil, errClosed }

type oneFrameConn struct{ frame []byte }

func (c *oneFrameConn) Send([]byte) error { return nil }

func (c *oneFrameConn) Receive() ([]byte, error) {
	if c.frame == nil {
		return nil, errClosed
	}
	f := c.frame
	c.frame = nil
	return f, nil
}
