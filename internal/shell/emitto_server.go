//go:build server

package shell

// Every page gets every event; a listener can filter only payloads carrying an id (see
// docs/DEV_ENVIRONMENT.md).
func (e *emitter) EmitTo(_ string, name string, data any) {
	e.Emit(name, data)
}
