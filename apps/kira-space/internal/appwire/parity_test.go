package appwire_test

import (
	"reflect"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/api"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// TestParity holds the typed services to the bound ones, both ways: the same services under the
// wired struct's names, the same methods, the same argument count. Service Test, which only a test
// build binds, is held to its table instead.
func TestParity(t *testing.T) {
	bound := map[string]int{}
	for _, m := range boundmethods.Of((&appwire.Wired{}).Bound()) {
		n := len(m.Params)
		if m.Context {
			n++
		}
		bound[m.FullName()] = n
	}
	for _, m := range testseam.Calls {
		n := 1 // ctx
		if _, none := m.Args.(hostcall.Empty); !none {
			n++
		}
		bound[m.Name] = n
	}
	typed := map[string]int{}
	wired := reflect.TypeFor[appwire.Wired]()
	for _, field := range reflect.VisibleFields(reflect.TypeFor[api.Services]()) {
		if field.Anonymous {
			continue
		}
		of, ok := wired.FieldByName(field.Name)
		if field.Name != testseam.Service && (!ok || of.Type.Elem().Name() != field.Type.Elem().Name()) {
			t.Errorf("api.Services.%s is no field of the same service in appwire.Wired", field.Name)
		}
		for j := range field.Type.NumMethod() {
			m := field.Type.Method(j)
			// In(0) is the receiver.
			typed[field.Type.Elem().Name()+"."+m.Name] = m.Type.NumIn() - 1
		}
	}
	for name, n := range bound {
		if got, ok := typed[name]; !ok || got != n {
			t.Errorf("%s takes %d arguments, typed: %d, present %t", name, n, got, ok)
		}
	}
	for name := range typed {
		if _, ok := bound[name]; !ok {
			t.Errorf("%s is typed but not bound", name)
		}
	}
}
