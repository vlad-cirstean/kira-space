//go:build server

// Package wirerecord records one value of every wire message by running the flow tests with a build
// overlay that reports bound calls, events and stream frames. No shipped code knows about it.
//
//	KIRA_WIRE_RECORD=write go test -tags server ./apps/kira-space/cmd/wirerecord -run TestRecord
//
// KIRA_WIRE_METHODS=Service.Method,… limits the run to those methods. KIRA_WIRE_RAW=<dir> keeps the
// reported values there; KIRA_WIRE_RECORD=merge rebuilds the data from them without running flows.
package wirerecord

import (
	"context"
	"io"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/procgroup"
)

const (
	flowPackages = "./apps/kira-space/internal/flows/..."
	recordedDir  = "apps/kira-space-gpui/crates/kira-wire/testdata/recorded"
	recordCmd    = "KIRA_WIRE_RECORD=write go test -tags server ./apps/kira-space/cmd/wirerecord -run TestRecord"
)

func repoRoot(t *testing.T) string {
	t.Helper()
	dir, err := os.Getwd()
	if err != nil {
		t.Fatal(err)
	}
	for {
		if _, err := os.Stat(filepath.Join(dir, "go.mod")); err == nil {
			return dir
		}
		up := filepath.Dir(dir)
		if up == dir {
			t.Fatal("no go.mod above the working directory")
		}
		dir = up
	}
}

func boundServices() ([]boundmethods.Method, map[string]reflect.Type) {
	services := (&appwire.Wired{}).Bound()
	receivers := map[string]reflect.Type{}
	for _, s := range services {
		t := reflect.TypeOf(s.Instance())
		receivers[t.Elem().Name()] = t
	}
	return boundmethods.Of(services), receivers
}

func TestRecord(t *testing.T) {
	mode := os.Getenv("KIRA_WIRE_RECORD")
	if mode != "write" && mode != "merge" {
		t.Logf("nothing to record: %s", recordCmd)
		return
	}
	root := repoRoot(t)
	methods, receivers := boundServices()
	var only []string
	if list := os.Getenv("KIRA_WIRE_METHODS"); list != "" {
		only = strings.Split(list, ",")
		for _, name := range only {
			if !slices.ContainsFunc(methods, func(m boundmethods.Method) bool { return m.FullName() == name }) {
				t.Fatalf("KIRA_WIRE_METHODS: %s is not a bound method", name)
			}
		}
	}
	raw := os.Getenv("KIRA_WIRE_RAW")
	if raw == "" {
		raw = t.TempDir()
	}
	var flowsFailed string
	if mode == "write" {
		flowsFailed = runFlows(t, root, raw, methods, receivers, only)
	}
	write(t, root, raw, methods, only)
	if flowsFailed != "" {
		t.Errorf("flow tests failed, so the data may be incomplete:\n%s", flowsFailed)
	}
}

// runFlows returns the tail of the output when a flow test failed.
func runFlows(t *testing.T, root, raw string, methods []boundmethods.Method, receivers map[string]reflect.Type, only []string) string {
	t.Helper()
	if err := os.MkdirAll(raw, 0o700); err != nil {
		t.Fatal(err)
	}
	old, err := filepath.Glob(filepath.Join(raw, "*.jsonl"))
	if err != nil {
		t.Fatal(err)
	}
	for _, f := range old {
		if err := os.Remove(f); err != nil {
			t.Fatal(err)
		}
	}
	rewritten := methods
	if only != nil {
		rewritten = slices.DeleteFunc(slices.Clone(methods), func(m boundmethods.Method) bool {
			return !slices.Contains(only, m.FullName())
		})
	}
	overlay := writeOverlay(t, root, t.TempDir(), rewritten, receivers)
	log, err := os.Create(filepath.Join(raw, "flows.log"))
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = log.Close() }()
	argv := []string{"go", "test", "-tags", "server", "-overlay", overlay, "-vet=off", "-count=1", "-timeout", "30m", flowPackages}
	env := append(os.Environ(), "KIRA_WIRE_OUT="+raw, "KIRA_CONTRACT=")
	exit, err := procgroup.RunSession(context.Background(), argv, procgroup.Opts{
		Dir: root, Env: env, Stdout: log, Stderr: log, Timeout: time.Hour, Grace: 5 * time.Second,
	})
	if err != nil {
		t.Fatal(err)
	}
	if exit.Code == 0 && !exit.TimedOut {
		return ""
	}
	if _, err := log.Seek(0, io.SeekStart); err != nil {
		t.Fatal(err)
	}
	b, err := io.ReadAll(log)
	if err != nil {
		t.Fatal(err)
	}
	var failed []string
	for line := range strings.Lines(string(b)) {
		if strings.HasPrefix(line, "--- FAIL") || strings.HasPrefix(line, "FAIL") || strings.HasPrefix(line, "# ") {
			failed = append(failed, strings.TrimRight(line, "\n"))
		}
	}
	return strings.Join(failed, "\n")
}
