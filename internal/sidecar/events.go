package sidecar

import (
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"

	"github.com/kirathecat/kira-studio/internal/appevent"
)

type emitter struct{ s *Server }

// Events puts pushes on the event lane, in call order. The shell resolves "focused" at delivery.
func (s *Server) Events() appevent.Emitter { return emitter{s} }

func (e emitter) Emit(name string, data any) { _ = e.s.emit(eventMessage{Channel: name}, data) }

func (e emitter) EmitTo(windowKey, name string, data any) {
	_ = e.s.emit(eventMessage{Channel: name, Window: windowKey}, data)
}

func (e emitter) EmitFocused(name string, data any) {
	_ = e.s.emit(eventMessage{Channel: name, Focused: true}, data)
}

// ErrEventTooLarge is Notice's refusal of a payload over the message limit.
var ErrEventTooLarge = errors.New("sidecar: event too large")

// Notice is Events().Emit for a sender that must know a payload over the limit was not sent.
func (s *Server) Notice(name string, data any) error {
	return s.emit(eventMessage{Channel: name}, data)
}

func (s *Server) emit(m eventMessage, data any) error {
	payload, err := json.Marshal(data)
	if err != nil {
		slog.Error("sidecar: encode event", "scope", "sidecar", "channel", m.Channel, "err", err)
		return fmt.Errorf("sidecar: encode event %s: %w", m.Channel, err)
	}
	m.Payload = payload
	b, err := json.Marshal(m)
	if err != nil {
		slog.Error("sidecar: encode event", "scope", "sidecar", "channel", m.Channel, "err", err)
		return fmt.Errorf("sidecar: encode event %s: %w", m.Channel, err)
	}
	if len(b) > maxJSONMessage {
		slog.Error("sidecar: event too large, dropped", "scope", "sidecar", "channel", m.Channel, "bytes", len(b))
		return ErrEventTooLarge
	}
	s.eventMu.Lock()
	defer s.eventMu.Unlock()
	s.eventSeq++
	if err := s.out.Send(LaneEvent, s.eventSeq, b); err != nil {
		slog.Debug("sidecar: event not sent", "scope", "sidecar", "channel", m.Channel, "err", err)
		return err
	}
	return nil
}
