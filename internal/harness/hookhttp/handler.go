// Package hookhttp is the one HTTP endpoint every provider's session-event listener serves: method,
// terminal header and token checks, a bounded read, then the provider's own decode.
package hookhttp

import (
	"errors"
	"io"
	"net/http"
	"strings"

	"github.com/kirathecat/kira-studio/internal/harness"
)

// HeaderTerminal names the terminal an event or statusline post belongs to.
const HeaderTerminal = "X-Kira-Terminal"

// Config wires Handler.
type Config struct {
	// Valid reports whether bearer is the token bound to terminal.
	Valid func(bearer, terminal string) bool
	// MaxBody bounds the request body; over it the reply is 413 and the event is dropped.
	MaxBody int64
	// Decode turns a body into the event; ok false is an event not tracked, accepted and dropped.
	Decode func(terminal string, body []byte) (ev harness.AgentEvent, ok bool, err error)
	// Encode builds the reply body for a non-empty Answer.
	Encode  func(ev harness.AgentEvent, text string) []byte
	OnEvent func(harness.AgentEvent)
	// Answer, when set, runs synchronously for an Answerable event.
	Answer func(harness.AgentEvent) string
}

// Guard answers a request that is not a POST of a terminal holding its own token, and returns the
// terminal id otherwise. A missing terminal is a 400: the listener never invents a terminal to
// attribute an orphaned post to. The token is bound to the terminal id, so one agent cannot post
// for another's terminal.
func Guard(w http.ResponseWriter, r *http.Request, valid func(bearer, terminal string) bool) (terminal string, ok bool) {
	if r.Method != http.MethodPost {
		w.WriteHeader(http.StatusMethodNotAllowed)
		return "", false
	}
	terminal = r.Header.Get(HeaderTerminal)
	if terminal == "" {
		w.WriteHeader(http.StatusBadRequest)
		return "", false
	}
	if !valid(Bearer(r), terminal) {
		w.WriteHeader(http.StatusUnauthorized)
		return "", false
	}
	return terminal, true
}

// ReadBody reads the request body up to max; on failure the status is already written.
func ReadBody(w http.ResponseWriter, r *http.Request, max int64) ([]byte, bool) {
	raw, err := io.ReadAll(http.MaxBytesReader(w, r.Body, max))
	if err != nil {
		var tooLarge *http.MaxBytesError
		if errors.As(err, &tooLarge) {
			w.WriteHeader(http.StatusRequestEntityTooLarge)
			return nil, false
		}
		w.WriteHeader(http.StatusBadRequest)
		return nil, false
	}
	return raw, true
}

// Bearer is the request's bearer token, "" when absent.
func Bearer(r *http.Request) string {
	tok, _ := strings.CutPrefix(r.Header.Get("Authorization"), "Bearer ")
	return tok
}

// Handler is the POST /hook endpoint. An Answerable event is answered synchronously before it is
// delivered; a non-empty answer that blocks a turn end is not delivered, and a read request
// never is.
func Handler(cfg Config) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		terminal, ok := Guard(w, r, cfg.Valid)
		if !ok {
			return
		}
		raw, ok := ReadBody(w, r, cfg.MaxBody)
		if !ok {
			return
		}
		ev, known, err := cfg.Decode(terminal, raw)
		if err != nil {
			w.WriteHeader(http.StatusBadRequest)
			return
		}
		if known && harness.Answerable(ev) && cfg.Answer != nil && cfg.Encode != nil {
			if text := cfg.Answer(ev); text != "" {
				w.Header().Set("Content-Type", "application/json")
				w.WriteHeader(http.StatusOK)
				_, _ = w.Write(cfg.Encode(ev, text))
				// A blocked turn end is no turn end: the agent goes on, so nothing sees one.
				if ev.Event != harness.EventTurnEnd && ev.Event != harness.EventReadRequest && cfg.OnEvent != nil {
					cfg.OnEvent(ev)
				}
				return
			}
		}
		if known && ev.Event != harness.EventReadRequest && cfg.OnEvent != nil {
			cfg.OnEvent(ev)
		}
		w.WriteHeader(http.StatusOK)
	}
}
