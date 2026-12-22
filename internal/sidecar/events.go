package sidecar

import (
	"encoding/json"
	"log/slog"

	"github.com/kirathecat/kira-studio/internal/appevent"
)

type emitter struct{ s *Server }

// Emitter puts pushes on the event lane, in call order. The shell resolves "focused" at delivery.
func (s *Server) Emitter() appevent.Emitter { return emitter{s} }

func (e emitter) Emit(name string, data any) { e.s.emit(eventMessage{Channel: name}, data) }

func (e emitter) EmitTo(windowKey, name string, data any) {
	e.s.emit(eventMessage{Channel: name, Window: windowKey}, data)
}

func (e emitter) EmitFocused(name string, data any) {
	e.s.emit(eventMessage{Channel: name, Focused: true}, data)
}

func (s *Server) emit(m eventMessage, data any) {
	payload, err := json.Marshal(data)
	if err != nil {
		slog.Error("sidecar: encode event", "scope", "sidecar", "channel", m.Channel, "err", err)
		return
	}
	m.Payload = payload
	b, err := json.Marshal(m)
	if err != nil {
		slog.Error("sidecar: encode event", "scope", "sidecar", "channel", m.Channel, "err", err)
		return
	}
	if len(b) > maxJSONMessage {
		slog.Error("sidecar: event too large, dropped", "scope", "sidecar", "channel", m.Channel, "bytes", len(b))
		return
	}
	s.eventMu.Lock()
	defer s.eventMu.Unlock()
	s.eventSeq++
	if err := s.out.send(LaneEvent, s.eventSeq, b); err != nil {
		slog.Debug("sidecar: event not sent", "scope", "sidecar", "channel", m.Channel, "err", err)
	}
}
