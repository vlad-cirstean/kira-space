package appevent

// Tap forwards every window-wide Emit to sink as well as the wrapped Emitter; window-addressed
// EmitTo and EmitFocused never reach the sink.
type Tap struct {
	Emitter
	sink func(name string, data any)
}

func NewTap(inner Emitter, sink func(name string, data any)) *Tap {
	return &Tap{Emitter: inner, sink: sink}
}

func (t *Tap) Emit(name string, data any) {
	t.Emitter.Emit(name, data)
	t.sink(name, data)
}
