package adapterhost

import (
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"runtime/debug"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/enginecache"
	"github.com/kirathecat/kira-studio/internal/jsonx"
)

// Data plane is a server, not a forwarder: frames parse only enough to route.

// AttachStream makes conn the renderer connection, subscribed to cache stats-changes for the status
// bar.
func (r *Router) AttachStream(conn StreamSession) (session *Session, detach func()) {
	session = newSession(conn)
	unsubscribeStats := r.cache.OnStatsChanged(func(stats enginecache.CacheStats) {
		r.pushCacheStats(session, stats)
	})
	return session, func() {
		unsubscribeStats()
		session.Close()
	}
}

// pushCacheStats emits an unsolicited cache:stats event frame the renderer's port handler
// dispatches on.
func (r *Router) pushCacheStats(session *Session, stats enginecache.CacheStats) {
	body, err := encodeEvent("cache:stats", stats)
	if err != nil {
		return
	}
	session.enqueueLocal(body)
}

// requestFrame is the envelope of one engine stream request.
type requestFrame struct {
	Kind    string          `json:"kind"`
	ID      int             `json:"id"`
	Op      string          `json:"op"`
	Payload json.RawMessage `json:"payload"`
}

// HandleDataFrame dispatches a frame; ping and cache:* skip connection scope, all ops are served
// in-process.
func (r *Router) HandleDataFrame(session *Session, frame []byte) {
	probe, ok := r.decodeFrame(session, frame)
	if !ok {
		return
	}

	// safeRun covers only Host.RunOp; Preview, Invalidate and cache fast paths skip it.
	defer func() {
		if rec := recover(); rec != nil {
			r.deps.Log("error", fmt.Sprintf("data frame panic: %v\n%s", rec, debug.Stack()))
			r.respondError(session, probe.ID, adapters.Internal(fmt.Sprintf("internal error: %v", rec), nil))
		}
	}()

	if session.strict && (probe.Op == "ping" || probe.Op == "cache:stats" || probe.Op == "cache:clear") && len(probe.Payload) > 0 {
		if err := jsonx.Strict(probe.Payload, &struct{}{}); err != nil {
			r.respondError(session, probe.ID, adapters.New(adapters.CodeQuery, probe.Op+": "+err.Error(), err))
			return
		}
	}

	switch probe.Op {
	case "ping":
		r.respondPing(session, probe.ID)
		return
	case "cache:stats":
		r.respondCacheStats(session, probe.ID)
		return
	case "cache:clear":
		r.cache.Clear()
		r.respond(session, probe.ID, struct{}{}, nil)
		return
	}

	r.handleDataOp(session, probe.Op, probe.ID, probe.Payload)
}

// HandleDataFrameAsync runs each frame on its own goroutine, blocking for a bounded slot; it spawns
// nothing once closed.
func (r *Router) HandleDataFrameAsync(session *Session, frame []byte) {
	if !session.acquireSlot() {
		return
	}
	go func() {
		defer session.releaseSlot()
		r.HandleDataFrame(session, frame)
	}()
}

// pingPayload is byte-compatible with the old ping that StatusBar.vue reads.
type pingPayload struct {
	Pong      bool  `json:"pong"`
	EnginePid int   `json:"enginePid"`
	At        int64 `json:"at"`
}

// respondPing answers the data plane's own health probe locally.
func (r *Router) respondPing(session *Session, id int) {
	r.respond(session, id, pingPayload{Pong: true, EnginePid: os.Getpid(), At: time.Now().UnixMilli()}, nil)
}

// decodeFrame reads a request envelope; false drops the frame. A strict session never drops one
// silently: it answers the request's id, or logs when the frame has none.
func (r *Router) decodeFrame(session *Session, frame []byte) (requestFrame, bool) {
	var probe requestFrame
	if !session.strict {
		err := json.Unmarshal(frame, &probe)
		return probe, err == nil && probe.Kind == "req"
	}
	err := jsonx.Strict(frame, &probe)
	if err == nil && probe.Kind == "req" {
		return probe, true
	}
	if err == nil {
		err = fmt.Errorf("unknown frame kind %q", probe.Kind)
	}
	r.deps.Log("error", "engine stream: bad request frame: "+err.Error())
	var head struct {
		ID *int `json:"id"`
	}
	if json.Unmarshal(frame, &head) == nil && head.ID != nil {
		r.respondError(session, *head.ID, adapters.New(adapters.CodeQuery, "bad request frame: "+err.Error(), err))
	}
	return probe, false
}

func decodeAndValidate[T interface{ Validate() error }](strict bool, payload json.RawMessage, out *T) error {
	unmarshal := json.Unmarshal
	if strict {
		unmarshal = jsonx.Strict
	}
	if err := unmarshal(payload, out); err != nil {
		return adapters.New(adapters.CodeQuery, err.Error(), err)
	}
	if err := (*out).Validate(); err != nil {
		return adapters.New(adapters.CodeQuery, err.Error(), err)
	}
	return nil
}

func (r *Router) handleDataOp(session *Session, op string, id int, payload json.RawMessage) {
	// Use session.ctx: a Background-derived op outlives its closed session.
	ctx := session.ctx
	switch op {
	case "data:read":
		var req ReadRequestWire
		if err := decodeAndValidate(session.strict, payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.Read(ctx, req)
		r.respond(session, id, resp, err)
	case "data:count":
		var req CountRequestWire
		if err := decodeAndValidate(session.strict, payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.Count(ctx, req)
		r.respond(session, id, resp, err)
	case "data:invalidate":
		var req InvalidateRequestWire
		if err := decodeAndValidate(session.strict, payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		r.dispatcher.Invalidate(req)
		r.respond(session, id, struct{}{}, nil)
	case "data:preview":
		var req PreviewRequestWire
		if err := decodeAndValidate(session.strict, payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.Preview(req)
		r.respond(session, id, resp, err)
	case "data:mutate":
		var req MutateRequestWire
		if err := decodeAndValidate(session.strict, payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.Mutate(ctx, req)
		r.respond(session, id, resp, err)
	case "data:execute":
		var req ExecuteRequestWire
		if err := decodeAndValidate(session.strict, payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.Execute(ctx, req)
		r.respond(session, id, resp, err)
	case "data:objectDownload":
		var req ObjectDownloadRequestWire
		if err := decodeAndValidate(session.strict, payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.ObjectDownload(ctx, req)
		r.respond(session, id, resp, err)
	default:
		r.respondError(session, id, adapters.New(adapters.CodeUnsupported, "unknown op: "+op, nil))
	}
}

// maxResponsePayloadBytes leaves envelope room under maxDataFrameBytes; oversize becomes an error,
// never a dropped response.
const maxResponsePayloadBytes = maxDataFrameBytes - 4096

// internalErrorFrame, prebuilt with id 0, answers when encodeError panics.
var internalErrorFrame []byte

func init() {
	internalErrorFrame = encodeError(0, "internal error", "", nil)
}

// safeEncodeError substitutes internalErrorFrame if encodeError panics, so id's request never
// hangs.
func safeEncodeError(id int, message, code string, details []byte) (body []byte) {
	defer func() {
		if recover() != nil {
			body = internalErrorFrame
		}
	}()
	return encodeError(id, message, code, details)
}

func (r *Router) respond(session *Session, id int, payload any, err error) {
	if err != nil {
		r.respondError(session, id, err)
		return
	}
	// The post-encode check backstops payload types this estimate misses or underestimates.
	if oversizedPagePayload(payload) {
		r.deps.Log("error", "response frame exceeds the size limit, substituting an error response")
		r.respondError(session, id, adapters.T(adapters.CodeQuery, "backend.studio.adapter.responseTooLarge.body", nil, nil))
		return
	}
	body, encErr := encodeResponse(id, payload)
	if encErr != nil {
		r.deps.Log("error", "failed to encode a response frame: "+encErr.Error())
		r.respondError(session, id, adapters.Contract("failed to encode the response", nil))
		return
	}
	if len(body) > maxResponsePayloadBytes {
		r.deps.Log("error", "response frame exceeds the size limit, substituting an error response")
		r.respondError(session, id, adapters.T(adapters.CodeQuery, "backend.studio.adapter.responseTooLarge.body", nil, nil))
		return
	}
	session.enqueueResponse(body)
}

// oversizedPagePayload checks the measured page size before encodePayload for Read and Execute
// responses.
func oversizedPagePayload(payload any) bool {
	switch v := payload.(type) {
	case ReadResponse:
		return pageTooLarge(v.Page.Size())
	case ExecuteResponse:
		total := 0
		for _, p := range v.Pages {
			total += p.Size()
		}
		return pageTooLarge(total)
	default:
		return false
	}
}

func pageTooLarge(rawBytes int) bool {
	return pageSizeEstimate(rawBytes) > maxResponsePayloadBytes
}

// maxErrorMessageBytes caps error text; an oversize frame would kill the Wails writer.
const maxErrorMessageBytes = 64 << 10

func capErrorMessage(msg string) string {
	if len(msg) <= maxErrorMessageBytes {
		return msg
	}
	return strings.ToValidUTF8(msg[:maxErrorMessageBytes], "") + "…"
}

func (r *Router) respondError(session *Session, id int, err error) {
	code := ""
	var details []byte
	var ae *adapters.Error
	if errors.As(err, &ae) {
		code = string(ae.Code)
		details = ae.Details
	}
	session.enqueueResponse(safeEncodeError(id, capErrorMessage(err.Error()), code, details))
}

func (r *Router) respondCacheStats(session *Session, id int) {
	body, err := encodeResponse(id, r.cache.Stats())
	if err != nil {
		r.respondError(session, id, adapters.Contract("failed to encode the response", nil))
		return
	}
	session.enqueueResponse(body)
}
