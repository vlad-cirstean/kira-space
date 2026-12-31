//go:build kiratest

package testbackend

import (
	"reflect"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// A row of testseam.Calls and a method of Test stand for each other, names and types.
func TestServiceMatchesCalls(t *testing.T) {
	methods := map[string]boundmethods.Method{}
	for _, m := range boundmethods.Of([]any{&Test{}}) {
		methods[m.FullName()] = m
	}
	empty := reflect.TypeOf(hostcall.Empty{})
	errType := reflect.TypeFor[error]()
	for _, row := range testseam.Calls {
		m, ok := methods[row.Name]
		if !ok {
			t.Errorf("%s: no method", row.Name)
			continue
		}
		delete(methods, row.Name)
		var params, results []reflect.Type
		if a := reflect.TypeOf(row.Args); a != empty {
			params = []reflect.Type{a}
		}
		if r := reflect.TypeOf(row.Result); r != empty {
			results = []reflect.Type{r}
		}
		results = append(results, errType)
		if !m.Context || !reflect.DeepEqual(m.Params, params) || !reflect.DeepEqual(m.Results, results) {
			t.Errorf("%s: method takes %v (context %v) and returns %v, row wants %v and %v",
				row.Name, m.Params, m.Context, m.Results, params, results)
		}
	}
	for name := range methods {
		t.Errorf("%s: no row in testseam.Calls", name)
	}
}
