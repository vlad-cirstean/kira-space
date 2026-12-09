package mobileweb

import (
	"bytes"
	"net/http"
	"sync"
	"time"

	"github.com/jellydator/ttlcache/v3"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// idemKeyHeader carries a per-intent UUID on each phone write, so a retry replays the first result;
// a reorder would otherwise move twice.
const (
	idemKeyHeader = "Idempotency-Key"
	idemTTL       = 10 * time.Minute
	idemCapacity  = 1024
	maxIdemBody   = 64 << 10
)

type idemEntry struct {
	route  string
	done   chan struct{}
	status int
	ctype  string
	body   []byte
}

type idemOutcome int

const (
	idemFresh idemOutcome = iota
	idemReplay
	idemMismatch
	idemInFlight
)

// idemStore keys entries by device and key; begin is check-then-add under a mutex.
type idemStore struct {
	mu sync.Mutex
	c  *ttlcache.Cache[string, *idemEntry]
}

func newIdemStore(ttl time.Duration) *idemStore {
	return &idemStore{c: ttlcache.New[string, *idemEntry](
		ttlcache.WithCapacity[string, *idemEntry](idemCapacity),
		ttlcache.WithTTL[string, *idemEntry](ttl),
		ttlcache.WithDisableTouchOnHit[string, *idemEntry](),
	)}
}

func idemID(device, key string) string { return device + "|" + key }

// begin claims the key for route or reports why not: finished replays, another route is a client
// bug, unfinished still runs.
func (st *idemStore) begin(device, key, route string) (*idemEntry, idemOutcome) {
	st.mu.Lock()
	defer st.mu.Unlock()
	id := idemID(device, key)
	if it := st.c.Get(id); it != nil {
		e := it.Value()
		if e.route != route {
			return e, idemMismatch
		}
		select {
		case <-e.done:
			return e, idemReplay
		default:
			return e, idemInFlight
		}
	}
	e := &idemEntry{route: route, done: make(chan struct{})}
	st.c.Set(id, e, ttlcache.DefaultTTL)
	return e, idemFresh
}

// finish stores a result so a retry replays it; a 5xx or silent handler is dropped, so the key may
// run again.
func (st *idemStore) finish(device, key string, e *idemEntry, status int, ctype string, body []byte) {
	st.mu.Lock()
	defer st.mu.Unlock()
	if status == 0 || status >= http.StatusInternalServerError {
		st.c.Delete(idemID(device, key))
		return
	}
	e.status, e.ctype, e.body = status, ctype, body
	close(e.done)
}

// recorder captures a response's status and optionally body while passing it through.
type recorder struct {
	http.ResponseWriter
	status  int
	capture bool
	buf     bytes.Buffer
}

func newRecorder(w http.ResponseWriter, capture bool) *recorder {
	return &recorder{ResponseWriter: w, capture: capture}
}

func (r *recorder) WriteHeader(code int) {
	r.status = code
	r.ResponseWriter.WriteHeader(code)
}

func (r *recorder) Write(b []byte) (int, error) {
	if r.status == 0 {
		r.status = http.StatusOK
	}
	if r.capture && r.buf.Len() < maxIdemBody {
		r.buf.Write(b)
	}
	return r.ResponseWriter.Write(b)
}

func (r *recorder) Unwrap() http.ResponseWriter { return r.ResponseWriter }

// idempotent wraps a POST write handler with the key protocol.
func (s *Server) idempotent(rt route, next deviceHandler) deviceHandler {
	routeID := rt.method + " " + rt.path
	return func(w http.ResponseWriter, r *http.Request, dev repos.MobileDeviceRow) {
		key := r.Header.Get(idemKeyHeader)
		if !ids.IsUUID(key) {
			writeErrorT(w, http.StatusBadRequest, string(ipcerr.CodeIdempotencyKey), "backend.space.mobileweb.idempotencyKey.body")
			return
		}
		e, outcome := s.idem.begin(dev.ID, key, routeID)
		switch outcome {
		case idemReplay:
			w.Header().Set("Content-Type", e.ctype)
			w.Header().Set("Idempotent-Replay", "true")
			w.WriteHeader(e.status)
			_, _ = w.Write(e.body)
			return
		case idemMismatch:
			writeErrorT(w, http.StatusUnprocessableEntity, string(ipcerr.CodeIdempotencyMismatch), "backend.space.mobileweb.idempotencyMismatch.body")
			return
		case idemInFlight:
			writeErrorT(w, http.StatusConflict, string(ipcerr.CodeConflict), "backend.space.mobileweb.requestInFlight.body")
			return
		}
		rec := newRecorder(w, true)
		defer func() {
			s.idem.finish(dev.ID, key, e, rec.status, rec.Header().Get("Content-Type"), rec.buf.Bytes())
		}()
		next(rec, r, dev)
	}
}
