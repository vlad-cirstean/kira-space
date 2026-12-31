// Package door holds every message between the Go block (database tools and the API client) and the
// core. Package out lists what the block asks, package in what the core asks.
//
// A call is `Method(ctx, Args) (Result, error)`, a notice `Method(Args)`; both always take one
// struct, Empty when there is nothing. The wire name is `Door<Group>.<Method>`, so no bound service
// may start with Door. Errors are *ipcerr.Error: a failed read is an error, never a zero value, and
// the block then keeps its closed answer (hold responses, exec tool off, unknown commands denied,
// exec refused). Ending ctx cancels the other side. Notices keep their order among themselves and
// with push events; a call has no order against a notice.
//
// When the block's program ends or restarts:
//   - The core drops the block's approvals, prompts and tracked processes, and ends its running
//     operations.
//   - Runner grants come back through Sessions.Restore. The runner proxy asks Sessions.Port per
//     connection, so a new port works.
//   - Grants of agents in local terminals are lost: their settings hold the old port and token.
//
// Message types are copies with JSON names, not imports, so the package imports nothing from this
// repository.
package door

import (
	"context"
	"fmt"
	"log/slog"
	"reflect"
)

// Empty is the message of a call with nothing to say.
type Empty struct{}

// Secret is a value that printing and logging hide; JSON carries it. Every type holding one, slices
// and maps included, needs its own LogValue: the JSON log handler would marshal it.
type Secret string

const hidden = "[hidden]"

func (Secret) String() string       { return hidden }
func (Secret) GoString() string     { return hidden }
func (Secret) LogValue() slog.Value { return slog.StringValue(hidden) }

// printed is the LogValue of a type that holds a Secret: fmt asks each Secret to hide itself.
func printed(v any) slog.Value { return slog.StringValue(fmt.Sprintf("%+v", v)) }

// SecretList and SecretMap are Secrets as a group.
type (
	SecretList []Secret
	SecretMap  map[string]Secret
)

func (l SecretList) LogValue() slog.Value { return printed(l) }
func (m SecretMap) LogValue() slog.Value  { return printed(m) }

// Row is one method of a door group.
type Row struct {
	// Name is the wire name.
	Name string
	Args reflect.Type
	// Result is nil for a notice.
	Result reflect.Type
}

// Rows lists the methods of the group interfaces, in the order given and by method name. It panics
// on a group that is not an interface and on a method of another shape.
func Rows(groups ...reflect.Type) []Row {
	var out []Row
	for _, g := range groups {
		if g.Kind() != reflect.Interface {
			panic(fmt.Sprintf("door: %s is not an interface", g))
		}
		for m := range g.Methods() {
			out = append(out, row(g, m))
		}
	}
	return out
}

func row(g reflect.Type, m reflect.Method) Row {
	t := m.Type
	r := Row{Name: "Door" + g.Name() + "." + m.Name}
	switch {
	case t.IsVariadic():
	case t.NumIn() == 1 && t.NumOut() == 0:
		r.Args = t.In(0)
	case t.NumIn() == 2 && t.NumOut() == 2 && t.In(0) == reflect.TypeFor[context.Context]() &&
		t.Out(1) == reflect.TypeFor[error]():
		r.Args, r.Result = t.In(1), t.Out(0)
	}
	if r.Args == nil || r.Args.Kind() != reflect.Struct || r.Result != nil && r.Result.Kind() != reflect.Struct {
		panic(fmt.Sprintf("door: %s is neither a call nor a notice: %s", r.Name, t))
	}
	return r
}
