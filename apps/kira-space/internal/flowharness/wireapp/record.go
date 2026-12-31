package wireapp

import (
	"bytes"
	"encoding/json"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"

	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/client"
	"github.com/kirathecat/kira-studio/internal/wirereport"
)

// recorder reports to cmd/wirerecord what crosses one backend's pipes: the values its overlay
// reports for a test that runs the app in its own process.
type recorder struct {
	sink wirereport.Sink

	mu    sync.Mutex
	calls map[uint64]boundCall
}

type boundCall struct {
	T      string          `json:"t"`
	Method string          `json:"method"`
	Args   json.RawMessage `json:"args"`
}

// newRecorder is nil when no folder is named.
func newRecorder(root string) *recorder {
	if !wirereport.Recording() {
		return nil
	}
	return &recorder{sink: wirereport.Sink{Root: root}, calls: map[uint64]boundCall{}}
}

func (r *recorder) tap(dir client.Dir, lane sidecar.Lane, id uint64, message []byte) {
	switch {
	case lane == sidecar.LaneControl && dir == client.Out:
		r.call(id, message)
	case lane == sidecar.LaneControl:
		r.answer(id, message)
	case lane == sidecar.LaneEvent && dir == client.In:
		var e sidecar.EventMessage
		if json.Unmarshal(message, &e) == nil && e.Channel != "" {
			r.sink.Put("event", e.Channel, true, e.Payload)
		}
	case lane == sidecar.LaneEngine && dir == client.Out:
		r.sink.EngineFrame(message)
	case lane == sidecar.LaneGitGraph && dir == client.Out:
		r.sink.GraphIn(message)
	case lane == sidecar.LaneGitGraph:
		r.sink.GraphOut(message)
	}
}

// call keeps a bound call until its answer says whether the arguments were accepted.
func (r *recorder) call(id uint64, message []byte) {
	var c boundCall
	// A test call is no product message: it has no recorded row.
	if json.Unmarshal(message, &c) != nil || c.T != sidecar.TypeCall || strings.HasPrefix(c.Method, testseam.Service+".") {
		return
	}
	r.mu.Lock()
	r.calls[id] = c
	r.mu.Unlock()
}

func (r *recorder) answer(id uint64, message []byte) {
	r.mu.Lock()
	c, ok := r.calls[id]
	delete(r.calls, id)
	r.mu.Unlock()
	if !ok {
		return
	}
	value, succeeded := bytes.CutPrefix(message, []byte(sidecar.ResultPrefix))
	if string(c.Args) != "[]" {
		r.sink.Put("args", c.Method, succeeded, c.Args)
	}
	if !succeeded {
		return
	}
	if v := bytes.TrimSuffix(value, []byte("}")); string(v) != "null" {
		r.sink.Put("result", c.Method, true, v)
	}
}
