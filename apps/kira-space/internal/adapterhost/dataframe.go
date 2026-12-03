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
)

// The data plane is a server, not a forwarder: a frame is parsed only enough to route (op, connectionId for
// connection-scoped ops), never fully, and never for relayed frames.

// AttachStream makes conn the current renderer connection: a Session (single writer) subscribed to cache
// stats-changed notifications for the status bar. detach supersedes it when the renderer closes.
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

// pushCacheStats emits an unsolicited cache:stats event frame — the exact shape port.ts's
// handleMessage dispatches on and data.onCacheStats consumes.
func (r *Router) pushCacheStats(session *Session, stats enginecache.CacheStats) {
	body, err := encodeEvent("cache:stats", stats)
	if err != nil {
		return
	}
	session.enqueueLocal(body)
}

// HandleDataFrame is rpc.ts's dispatch as a router: ping is answered in-process, cache:stats and
// cache:clear are not connection-scoped, and every other op is served in-process (every kind is native).
func (r *Router) HandleDataFrame(session *Session, frame []byte) {
	var probe struct {
		Kind    string          `json:"kind"`
		ID      int             `json:"id"`
		Op      string          `json:"op"`
		Payload json.RawMessage `json:"payload"`
	}
	if err := json.Unmarshal(frame, &probe); err != nil || probe.Kind != "req" {
		// Matches stdio-main.ts's own "dropped an unparseable frame" / kind-check no-op.
		return
	}

	// safeRun covers only calls routed through Host.RunOp. Dispatcher.Preview skips RunOp (it must not hit
	// the op log), as do Invalidate, the cache fast paths and RunOp result type assertions.
	defer func() {
		if rec := recover(); rec != nil {
			r.deps.Log("error", fmt.Sprintf("data frame panic: %v\n%s", rec, debug.Stack()))
			r.respondError(session, probe.ID, adapters.Internal(fmt.Sprintf("internal error: %v", rec), nil))
		}
	}()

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

// HandleDataFrameAsync runs each frame on its own goroutine, bounded: it blocks for a concurrency slot (or
// session close) before spawning, and returns without spawning once closed.
func (r *Router) HandleDataFrameAsync(session *Session, frame []byte) {
	if !session.acquireSlot() {
		return
	}
	go func() {
		defer session.releaseSlot()
		r.HandleDataFrame(session, frame)
	}()
}

// pingPayload is port.ts's PingPayload, byte-compatible with the old rpc.ts ping; state/engine.ts and
// StatusBar.vue read it unchanged.
type pingPayload struct {
	Pong      bool  `json:"pong"`
	EnginePid int   `json:"enginePid"`
	At        int64 `json:"at"`
}

// respondPing answers the data plane's own health probe locally.
func (r *Router) respondPing(session *Session, id int) {
	r.respond(session, id, pingPayload{Pong: true, EnginePid: os.Getpid(), At: time.Now().UnixMilli()}, nil)
}

func decodeAndValidate[T interface{ Validate() error }](payload json.RawMessage, out *T) error {
	if err := json.Unmarshal(payload, out); err != nil {
		return adapters.New(adapters.CodeQuery, err.Error(), err)
	}
	if err := (*out).Validate(); err != nil {
		return adapters.New(adapters.CodeQuery, err.Error(), err)
	}
	return nil
}

func (r *Router) handleDataOp(session *Session, op string, id int, payload json.RawMessage) {
	// session.ctx, not context.Background(): a Background-derived op is bounded only by an explicit
	// ops:cancel and outlives its closed session.
	ctx := session.ctx
	switch op {
	case "data:read":
		var req ReadRequestWire
		if err := decodeAndValidate(payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.Read(ctx, req)
		r.respond(session, id, resp, err)
	case "data:count":
		var req CountRequestWire
		if err := decodeAndValidate(payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.Count(ctx, req)
		r.respond(session, id, resp, err)
	case "data:invalidate":
		var req InvalidateRequestWire
		if err := decodeAndValidate(payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		r.dispatcher.Invalidate(req)
		r.respond(session, id, struct{}{}, nil)
	case "data:preview":
		var req PreviewRequestWire
		if err := decodeAndValidate(payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.Preview(req)
		r.respond(session, id, resp, err)
	case "data:mutate":
		var req MutateRequestWire
		if err := decodeAndValidate(payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.Mutate(ctx, req)
		r.respond(session, id, resp, err)
	case "data:execute":
		var req ExecuteRequestWire
		if err := decodeAndValidate(payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.Execute(ctx, req)
		r.respond(session, id, resp, err)
	case "data:objectDownload":
		var req ObjectDownloadRequestWire
		if err := decodeAndValidate(payload, &req); err != nil {
			r.respondError(session, id, err)
			return
		}
		resp, err := r.dispatcher.ObjectDownload(ctx, req)
		r.respond(session, id, resp, err)
	default:
		r.respondError(session, id, adapters.New(adapters.CodeUnsupported, "unknown op: "+op, nil))
	}
}

// maxResponsePayloadBytes leaves room for the frame envelope under maxDataFrameBytes. An oversize payload
// becomes an error response; a dropped response could never settle its pending request.
const maxResponsePayloadBytes = maxDataFrameBytes - 4096

// internalErrorFrame answers when encodeError itself panics (flatbuffers builder limits); prebuilt with id
// 0 so the fallback cannot fail.
var internalErrorFrame []byte

func init() {
	internalErrorFrame = encodeError(0, "internal error", "", nil)
}

// safeEncodeError calls encodeError, substituting internalErrorFrame if it panics — still must not
// leave id's pending request unanswered forever.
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
	// The post-encode check stays as the correctness backstop for every payload type this estimate
	// doesn't cover (or underestimates).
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

// oversizedPagePayload checks the size before encodePayload for ReadResponse/ExecuteResponse, whose size is
// measured (page.Page.Size()), not estimated (docs/PERF.md).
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

// maxErrorMessageBytes caps an error frame's text: a driver can echo a huge statement back, and an
// error frame over the Wails frame limit would otherwise kill the writer.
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
