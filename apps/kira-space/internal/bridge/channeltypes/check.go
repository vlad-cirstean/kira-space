package channeltypes

import (
	"fmt"
	"reflect"

	"github.com/kirathecat/kira-studio/internal/appevent"
)

var payloads = func() map[string]reflect.Type {
	out := make(map[string]reflect.Type, len(Rows))
	for _, r := range Rows {
		out[r.Name] = reflect.TypeOf(r.Payload)
	}
	return out
}()

// Check reports an emit whose channel has no row or whose payload is not of the row's type. A
// pointer to the row's type passes: it marshals to the same JSON.
func Check(name string, data any) error {
	want, ok := payloads[name]
	if !ok {
		return fmt.Errorf("channeltypes: channel %q has no row", name)
	}
	got := reflect.TypeOf(data)
	if got != nil && got.Kind() == reflect.Pointer && got.Elem() == want {
		return nil
	}
	if got != want {
		return fmt.Errorf("channeltypes: channel %q emitted %v, its row says %v", name, got, want)
	}
	return nil
}

type checked struct {
	next appevent.Emitter
	fail func(error)
}

// Checked forwards to next and reports every emit Check refuses to fail.
func Checked(next appevent.Emitter, fail func(error)) appevent.Emitter {
	return checked{next: next, fail: fail}
}

func (c checked) check(name string, data any) {
	if err := Check(name, data); err != nil {
		c.fail(err)
	}
}

func (c checked) Emit(name string, data any) {
	c.check(name, data)
	c.next.Emit(name, data)
}

func (c checked) EmitTo(windowKey, name string, data any) {
	c.check(name, data)
	c.next.EmitTo(windowKey, name, data)
}

func (c checked) EmitFocused(name string, data any) {
	c.check(name, data)
	c.next.EmitFocused(name, data)
}
