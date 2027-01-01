package sidecar

import (
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"time"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/jsonx"
)

func unavailable(method string) error {
	return devError(ipcerr.CodeUnavailable, "%s: the desktop shell is gone", method)
}

// Call asks the shell to do method and decodes the answer into result, which may be nil. A closed
// connection fails it; ctx ending tells the shell to stop.
func (s *Server) Call(ctx context.Context, method string, args, result any) error {
	return s.CallDrain(ctx, method, args, result, 0)
}

// CallDrain is Call for a method whose cancelled run still has something to report: after ctx ends
// it waits up to drain for the shell's answer, and a result that arrives is the call's.
func (s *Server) CallDrain(ctx context.Context, method string, args, result any, drain time.Duration) error {
	b, err := json.Marshal(callMessage{T: tCall, Method: method, Args: args})
	if err != nil {
		return fmt.Errorf("sidecar: encode %s: %w", method, err)
	}
	id := s.hostID.Add(1)
	reply := make(chan hostReply, 1)
	s.mu.Lock()
	s.pending[id] = reply
	s.mu.Unlock()
	defer func() {
		s.mu.Lock()
		delete(s.pending, id)
		s.mu.Unlock()
	}()
	select {
	case <-s.done:
		return unavailable(method)
	default:
	}
	if err := s.out.Send(LaneHost, id, b); err != nil {
		return unavailable(method)
	}
	select {
	case r := <-reply:
		return r.decode(method, result)
	case <-s.done:
		return unavailable(method)
	case <-ctx.Done():
		s.sendMain(LaneHost, id, bareMessage{T: tCancel})
	}
	if drain > 0 {
		select {
		case r := <-reply:
			// An error answer only says the call was cancelled, which ctx says better.
			if r.err == nil {
				return r.decode(method, result)
			}
		case <-s.done:
		case <-time.After(drain):
		}
	}
	return ctx.Err()
}

// decode reads the answer into result, which may be nil.
func (r hostReply) decode(method string, result any) error {
	if r.err != nil {
		return r.err
	}
	if result == nil {
		return nil
	}
	if err := jsonx.Strict(r.value, result); err != nil {
		slog.Error("sidecar: bad host call answer", "scope", "sidecar", "method", method, "reason", jsonx.Reason(err))
		return ipcerr.Internal(method + ": bad answer from the desktop shell")
	}
	return nil
}

func (s *Server) hostAnswer(id uint64, m inbound, cause error) {
	s.mu.Lock()
	reply := s.pending[id]
	delete(s.pending, id)
	s.mu.Unlock()
	if reply == nil {
		return
	}
	if cause != nil {
		slog.Error("sidecar: bad host message", "scope", "sidecar", "t", m.T, "reason", jsonx.Reason(cause))
		reply <- hostReply{err: devError(ipcerr.CodeInternal, "bad answer from the desktop shell")}
		return
	}
	switch m.T {
	case tResult:
		reply <- hostReply{value: m.Value}
	case tError:
		var ie ipcerr.Error
		if err := jsonx.Strict(m.Error, &ie); err != nil || ie.Code == "" {
			slog.Error("sidecar: bad host call error", "scope", "sidecar")
			reply <- hostReply{err: devError(ipcerr.CodeInternal, "bad error from the desktop shell")}
			return
		}
		reply <- hostReply{err: &ie}
	default:
		reply <- hostReply{err: devError(ipcerr.CodeInternal, "bad answer from the desktop shell: %s", m.T)}
	}
}
