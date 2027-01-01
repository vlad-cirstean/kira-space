package sidecar

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"reflect"
	"runtime/debug"
	"strings"

	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/jsonx"
)

var errorType = reflect.TypeFor[error]()

type boundMethod struct {
	fn           reflect.Value
	needsContext bool
}

// Bindings calls bound service methods by "Service.Method" with JSON arguments.
type Bindings struct {
	methods  map[string]boundMethod
	forwards map[string]Forwarder
}

// Forwarder answers every method of one service with the arguments still encoded, for a service
// another process holds. method is the full "Service.Method".
type Forwarder func(ctx context.Context, method string, args []json.RawMessage) (any, error)

// NewBindings binds every method boundmethods finds on services.
func NewBindings(services []any) *Bindings {
	d := &Bindings{methods: map[string]boundMethod{}}
	for _, m := range boundmethods.Of(services) {
		d.methods[m.FullName()] = boundMethod{fn: m.Func(), needsContext: m.Context}
	}
	return d
}

// Forward sends calls to fn: those of a service that are not bound here, or, for a full
// "Service.Method" name, that one even when it is bound. Set up before Serve.
func (d *Bindings) Forward(service string, fn Forwarder) {
	if d.forwards == nil {
		d.forwards = map[string]Forwarder{}
	}
	d.forwards[service] = fn
}

// bound reports whether name is a method bound here, forwarded services excluded.
func (d *Bindings) bound(name string) bool {
	_, ok := d.methods[name]
	return ok
}

// Call runs name with args, each decoded on its own. A method's error, a bad argument and a panic
// come back as *ipcerr.Error. Arguments are never logged: they can hold secrets.
func (d *Bindings) Call(ctx context.Context, name string, args []json.RawMessage) (result any, err error) {
	m, ok := d.methods[name]
	forward := d.forwards[name]
	if !ok && forward == nil {
		service, _, _ := strings.Cut(name, ".")
		if forward = d.forwards[service]; forward == nil {
			return nil, devError(ipcerr.CodeUnknownMethod, "unknown method %s", name)
		}
	}
	defer func() {
		if v := recover(); v != nil {
			slog.Error("bound method panicked", "scope", "sidecar", "method", name, "panic", fmt.Sprint(v), "stack", string(debug.Stack()))
			result, err = nil, devError(ipcerr.CodeInternal, "%s: panic: %v", name, v)
		}
	}()
	if forward != nil {
		if result, err = forward(ctx, name, args); err != nil {
			return nil, ipcerr.Wrap(err)
		}
		return result, nil
	}

	ft := m.fn.Type()
	offset := 0
	if m.needsContext {
		offset = 1
	}
	if len(args)+offset != ft.NumIn() {
		return nil, devError(ipcerr.CodeBadRequest, "%s expects %d arguments, got %d", name, ft.NumIn(), len(args)+offset)
	}
	in := make([]reflect.Value, ft.NumIn())
	if m.needsContext {
		in[0] = reflect.ValueOf(ctx)
	}
	for i, arg := range args {
		v := reflect.New(ft.In(offset + i))
		if err := jsonx.Strict(arg, v.Interface()); err != nil {
			return nil, devError(ipcerr.CodeBadRequest, "%s: could not parse argument #%d: %s", name, i, jsonx.Reason(err))
		}
		in[offset+i] = v.Elem()
	}

	var out []reflect.Value
	if ft.IsVariadic() {
		out = m.fn.CallSlice(in)
	} else {
		out = m.fn.Call(in)
	}

	var values []any
	var failures []error
	for _, v := range out {
		if v.Type() == errorType {
			if !v.IsNil() {
				failures = append(failures, v.Interface().(error))
			}
			continue
		}
		values = append(values, v.Interface())
	}
	if len(failures) > 0 {
		return nil, ipcerr.Wrap(errors.Join(failures...))
	}
	switch len(values) {
	case 0:
		return nil, nil
	case 1:
		return values[0], nil
	default:
		return values, nil
	}
}

// devError is a protocol failure no user can act on, so its text stays English.
func devError(code ipcerr.Code, format string, args ...any) *ipcerr.Error {
	e := ipcerr.Contract(format, args...)
	e.Code = string(code)
	return e
}
