// Package boundmethods lists the methods a Wails binding would expose on a set of services. The
// flow coverage test, the sidecar dispatcher and genwire read the same walk.
package boundmethods

import (
	"context"
	"reflect"

	"github.com/wailsapp/wails/v3/pkg/application"
)

// Shutdowner is a service that releases what it holds when the app quits.
type Shutdowner interface{ ServiceShutdown() error }

// excluded are the hooks the host calls itself, never the renderer.
var excluded = map[string]bool{"ServiceName": true, "ServiceStartup": true, "ServiceShutdown": true, "ServeHTTP": true}

// Method is one callable method of a service.
type Method struct {
	Service string
	Name    string
	// Context reports a leading context.Context, which the caller supplies and Params omits.
	Context bool
	Params  []reflect.Type
	Results []reflect.Type

	receiver reflect.Value
	index    int
}

// FullName is Service.Method, the name a caller uses.
func (m Method) FullName() string { return m.Service + "." + m.Name }

// Func is the method bound to its service instance.
func (m Method) Func() reflect.Value { return m.receiver.Method(m.index) }

var contextType = reflect.TypeFor[context.Context]()

// Of walks services in order, each service's methods by name.
func Of(services []application.Service) []Method {
	var out []Method
	for _, s := range services {
		receiver := reflect.ValueOf(s.Instance())
		t := receiver.Type()
		service := t.Name()
		if t.Kind() == reflect.Pointer {
			service = t.Elem().Name()
		}
		for i := range t.NumMethod() {
			method := t.Method(i)
			if excluded[method.Name] {
				continue
			}
			m := Method{Service: service, Name: method.Name, receiver: receiver, index: i}
			// In(0) is the receiver.
			first := 1
			if method.Type.NumIn() > 1 && method.Type.In(1) == contextType {
				m.Context, first = true, 2
			}
			for p := first; p < method.Type.NumIn(); p++ {
				m.Params = append(m.Params, method.Type.In(p))
			}
			for r := range method.Type.NumOut() {
				m.Results = append(m.Results, method.Type.Out(r))
			}
			out = append(out, m)
		}
	}
	return out
}
