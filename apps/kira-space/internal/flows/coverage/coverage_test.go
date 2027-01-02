// Package coverage fails when a bound method or git request has no flow-test call; name match
// only; exemptions in exempt.txt as `name: reason`.
package coverage_test

import (
	"os"
	"reflect"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/api"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

func TestMain(m *testing.M) { os.Exit(rig.Main(m)) }

// gitRequests are the request names the git router served, recorded from the deleted Go code.
func gitRequests(t *testing.T) []string {
	t.Helper()
	raw, err := os.ReadFile("testdata/git-requests.txt")
	if err != nil {
		t.Fatal(err)
	}
	out := strings.Fields(string(raw))
	if len(out) < 20 {
		t.Fatalf("parsed %d git requests from handlers.go, parser out of date", len(out))
	}
	return out
}

// boundMethods reads the generated client of every bound service but Test; wireapp's parity test
// holds it equal to what the backend binds.
func boundMethods(t *testing.T) []string {
	t.Helper()
	var svcs []any
	var add func(fields reflect.Value)
	add = func(fields reflect.Value) {
		for i := range fields.NumField() {
			switch field := fields.Type().Field(i); {
			case field.Anonymous: // the block's services
				add(fields.Field(i))
			case field.Name != "Test":
				svcs = append(svcs, fields.Field(i).Interface())
			}
		}
	}
	add(reflect.ValueOf(api.New(nil)).Elem())
	out := flowtest.BoundMethods(svcs)
	if len(out) < 500 {
		t.Fatalf("read %d bound methods from the client, reflection out of date", len(out))
	}
	return out
}

func TestEveryBoundMethodAndRequestHasAFlow(t *testing.T) {
	names := append(boundMethods(t), gitRequests(t)...)
	flowtest.CheckCoverage(t, "bound", names, "..", ".", "exempt.txt")
}
