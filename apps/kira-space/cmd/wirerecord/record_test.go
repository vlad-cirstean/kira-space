// Package wirerecord records one value of every wire message of the Go block and its doors by
// running the flow tests, whose harness reports the bound calls, events and stream frames that
// cross the backend's pipes. The recorded values of the other services are fixed data.
//
//	KIRA_WIRE_RECORD=write go test -tags server ./apps/kira-space/cmd/wirerecord -run TestRecord
//
// KIRA_WIRE_METHODS=Service.Method,… limits the run to those methods and door calls; "Door" is
// every door. KIRA_WIRE_RAW=<dir> keeps the reported values there; KIRA_WIRE_RECORD=merge rebuilds
// the data from them without running flows.
package wirerecord

import (
	"context"
	"io"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	goblock "github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/doorwire"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const (
	flowPackages = "./apps/kira-space/internal/flows/..."
	recordedDir  = "apps/kira-space-gpui/crates/kira-wire/testdata/recorded"
	registryDir  = "apps/kira-space-gpui/crates/kira-wire/tests/registry"
	recordCmd    = "KIRA_WIRE_RECORD=write go test -tags server ./apps/kira-space/cmd/wirerecord -run TestRecord"
)

func boundServices() []boundmethods.Method { return boundmethods.Of((&goblock.Block{}).Services()) }

func TestRecord(t *testing.T) {
	mode := os.Getenv("KIRA_WIRE_RECORD")
	if mode != "write" && mode != "merge" {
		t.Logf("nothing to record: %s", recordCmd)
		return
	}
	root := testx.RepoRoot(t)
	methods := boundServices()
	var only []string
	if list := os.Getenv("KIRA_WIRE_METHODS"); list != "" {
		doors := doorNames()
		for name := range strings.SplitSeq(list, ",") {
			switch {
			case name == doorwire.Prefix:
				only = append(only, doors...)
			case slices.Contains(doors, name), slices.ContainsFunc(methods, func(m boundmethods.Method) bool { return m.FullName() == name }):
				only = append(only, name)
			default:
				t.Fatalf("KIRA_WIRE_METHODS: %s is not a bound method or a door", name)
			}
		}
	}
	raw := os.Getenv("KIRA_WIRE_RAW")
	if raw == "" {
		raw = t.TempDir()
	}
	var flowsFailed string
	if mode == "write" {
		flowsFailed = runFlows(t, root, raw)
	}
	write(t, root, raw, methods, only)
	if flowsFailed != "" {
		t.Errorf("flow tests failed, so the data may be incomplete:\n%s", flowsFailed)
	}
}

// runFlows returns the tail of the output when a flow test failed.
func runFlows(t *testing.T, root, raw string) string {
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
	log, err := os.Create(filepath.Join(raw, "flows.log"))
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = log.Close() }()
	argv := []string{"go", "test", "-tags", "server", "-vet=off", "-count=1", "-timeout", "30m", flowPackages}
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
