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

	"github.com/wailsapp/wails/v3/pkg/application"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// Methods a bound service has for its host, never callable from the shell (Wails bindings.go).
var reservedMethods = map[string]bool{
	"ServiceName": true, "ServiceStartup": true, "ServiceShutdown": true, "ServeHTTP": true,
}

var (
	contextType = reflect.TypeFor[context.Context]()
	errorType   = reflect.TypeFor[error]()
)

type boundMethod struct {
	fn           reflect.Value
	needsContext bool
}

// Dispatcher calls bound service methods by "Service.Method" with JSON arguments, with the
// semantics of Wails' bindings.
type Dispatcher struct {
	methods map[string]boundMethod
}

// NewDispatcher binds names, each "Service.Method" of one of services.
func NewDispatcher(services []application.Service, names []string) (*Dispatcher, error) {
	byName := map[string]reflect.Value{}
	for _, s := range services {
		v := reflect.ValueOf(s.Instance())
		t := strings.TrimPrefix(v.Type().String(), "*")
		byName[t[strings.LastIndex(t, ".")+1:]] = v
	}
	d := &Dispatcher{methods: map[string]boundMethod{}}
	for _, name := range names {
		service, method, _ := strings.Cut(name, ".")
		if reservedMethods[method] {
			continue
		}
		v, ok := byName[service]
		if !ok {
			return nil, fmt.Errorf("sidecar: method %s: no service %s", name, service)
		}
		fn := v.MethodByName(method)
		if !fn.IsValid() {
			return nil, fmt.Errorf("sidecar: method %s: no such method", name)
		}
		ft := fn.Type()
		d.methods[name] = boundMethod{fn: fn, needsContext: ft.NumIn() > 0 && ft.In(0) == contextType}
	}
	return d, nil
}

// Call runs name with args, each decoded on its own. A method's error, a bad argument and a panic
// come back as *ipcerr.Error. Arguments are never logged: they can hold secrets.
func (d *Dispatcher) Call(ctx context.Context, name string, args []json.RawMessage) (result any, err error) {
	m, ok := d.methods[name]
	if !ok {
		return nil, devError(ipcerr.CodeUnknownMethod, "unknown method %s", name)
	}
	defer func() {
		if v := recover(); v != nil {
			slog.Error("bound method panicked", "scope", "sidecar", "method", name, "panic", fmt.Sprint(v), "stack", string(debug.Stack()))
			result, err = nil, devError(ipcerr.CodeInternal, "%s: panic: %v", name, v)
		}
	}()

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
		if err := json.Unmarshal(arg, v.Interface()); err != nil {
			return nil, devError(ipcerr.CodeBadRequest, "%s: could not parse argument #%d: %s", name, i, err)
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
