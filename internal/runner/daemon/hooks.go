package daemon

import (
	"crypto/hmac"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/hex"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// MaxHookRequest bounds a hook request body. A body past proto.MaxHookBody is slimmed to the
// fields the desktop decodes before it is journaled.
const MaxHookRequest = 4 << 20

// Request headers of the hook endpoint.
const (
	HeaderTerminal    = "X-Kira-Terminal"     // terminal id, equal to the runner session id
	HeaderHookTimeout = "X-Kira-Hook-Timeout" // seconds a decision hook may wait for the desktop
)

// DefaultDecisionTimeout is how long a decision hook waits for the desktop when the request names
// no timeout.
const DefaultDecisionTimeout = 60 * time.Second

const maxDecisionTimeout = time.Hour

// OfflineReason is the reason a decision hook gets when the desktop does not answer.
const OfflineReason = "Kira desktop offline"

// decisionEvents are the hook events that wait for the desktop. The value builds the body answered
// when no desktop replies: a permission request is denied (fail closed, never silent proceed), a
// stop or compacted start proceeds with no added text.
var decisionEvents = map[string]func(reason string) []byte{
	"Stop":         func(string) []byte { return []byte("{}") },
	"SessionStart": func(string) []byte { return []byte("{}") },
	"PermissionRequest": func(reason string) []byte {
		return denyBody(map[string]any{
			"hookEventName": "PermissionRequest",
			"decision":      map[string]any{"behavior": "deny", "message": reason},
		})
	},
}

// DecisionDeny returns the body that denies a hook that waits for the desktop's decision, with
// reason; false for any other hook body. A desktop with no way to decide answers with it at once
// instead of leaving the agent to wait for the timeout.
func DecisionDeny(body []byte, reason string) ([]byte, bool) {
	var ev struct {
		Name string `json:"hook_event_name"`
	}
	if json.Unmarshal(body, &ev) != nil {
		return nil, false
	}
	deny, ok := decisionEvents[ev.Name]
	if !ok {
		return nil, false
	}
	return deny(reason), true
}

func denyBody(specific map[string]any) []byte {
	b, err := json.Marshal(map[string]any{"hookSpecificOutput": specific})
	if err != nil {
		panic(err) // plain maps of strings: cannot fail
	}
	return b
}

// slimKeys are the top-level fields of a hook body that the desktop's event decoder reads.
var slimKeys = []string{
	"hook_event_name", "session_id", "cwd", "tool_name", "tool_use_id", "notification_type",
	"message", "source", "reason", "last_assistant_message", "agent_id", "background_tasks",
}

// slim cuts body to slimKeys (plus tool_input for a decision, which the desktop shows), and each
// background task to id, type and status. ok is false when body is not a JSON object or is still
// too large.
func slim(body []byte, decision bool) ([]byte, bool) {
	var in map[string]json.RawMessage
	if err := json.Unmarshal(body, &in); err != nil {
		return nil, false
	}
	keep := slimKeys
	if decision {
		keep = append(append([]string(nil), slimKeys...), "tool_input")
	}
	out := make(map[string]json.RawMessage, len(keep)+1)
	for _, k := range keep {
		if v, ok := in[k]; ok {
			out[k] = v
		}
	}
	if raw, ok := out["background_tasks"]; ok {
		var tasks []map[string]json.RawMessage
		if json.Unmarshal(raw, &tasks) == nil {
			for i, t := range tasks {
				tasks[i] = map[string]json.RawMessage{"id": t["id"], "type": t["type"], "status": t["status"]}
			}
			if b, err := json.Marshal(tasks); err == nil {
				out["background_tasks"] = b
			}
		}
	}
	out["kira_slimmed"] = json.RawMessage("true")
	b, err := json.Marshal(out)
	if err != nil || len(b) > proto.MaxHookBody {
		return nil, false
	}
	return b, true
}

type waitKey struct {
	session string
	seq     uint64
}

// hookRelay is the daemon's hook endpoint. An agent's hook shim posts here; the event is
// journaled durably before the shim gets its answer.
type hookRelay struct {
	mgr     *Manager
	token   string
	timeout time.Duration

	mu      sync.Mutex
	waiting map[waitKey]chan []byte
}

// tokenFor is the bearer one terminal's agent gets: an HMAC of the terminal id under the daemon's
// secret, so an agent's token authenticates its own terminal and no other.
func (h *hookRelay) tokenFor(terminal string) string {
	mac := hmac.New(sha256.New, []byte(h.token))
	mac.Write([]byte(terminal))
	return hex.EncodeToString(mac.Sum(nil))
}

func (h *hookRelay) validFor(bearer, terminal string) bool {
	return subtle.ConstantTimeCompare([]byte(bearer), []byte(h.tokenFor(terminal))) == 1
}

func newHookRelay(mgr *Manager, token string, timeout time.Duration) *hookRelay {
	return &hookRelay{mgr: mgr, token: token, timeout: timeout, waiting: map[waitKey]chan []byte{}}
}

// reply hands the desktop's answer to the waiting hook, if it still waits.
func (h *hookRelay) reply(session string, seq uint64, body []byte) {
	h.mu.Lock()
	ch, ok := h.waiting[waitKey{session, seq}]
	delete(h.waiting, waitKey{session, seq})
	h.mu.Unlock()
	if ok {
		ch <- body // buffered 1, one sender: the entry was just removed
	}
}

func (h *hookRelay) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	if r.URL.Path != "/hook" {
		w.WriteHeader(http.StatusNotFound)
		return
	}
	if r.Method != http.MethodPost {
		w.WriteHeader(http.StatusMethodNotAllowed)
		return
	}
	terminal := r.Header.Get(HeaderTerminal)
	if terminal == "" {
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	if !h.validFor(bearer(r), terminal) {
		w.WriteHeader(http.StatusUnauthorized)
		return
	}
	body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, MaxHookRequest))
	if err != nil {
		var tooLarge *http.MaxBytesError
		if errors.As(err, &tooLarge) {
			w.WriteHeader(http.StatusRequestEntityTooLarge)
			return
		}
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	var head struct {
		Event string `json:"hook_event_name"`
	}
	if json.Unmarshal(body, &head) != nil {
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	deny, decision := decisionEvents[head.Event]
	sess, ok := h.mgr.Session(terminal)
	if !ok {
		w.WriteHeader(http.StatusNotFound)
		return
	}
	if len(body) > proto.MaxHookBody {
		slimmed, ok := slim(body, decision)
		if !ok {
			if decision {
				writeJSON(w, deny("hook body too large"))
				return
			}
			w.WriteHeader(http.StatusRequestEntityTooLarge)
			return
		}
		body = slimmed
	}
	// Register before the append: the record reaches the desktop as soon as it is durable, and
	// its reply may beat the return of AppendHook.
	var ch chan []byte
	h.mgr.cfg.Log.Debug("hook received", "session", terminal, "decision", decision)
	seq, err := h.appendHook(sess, terminal, body, decision, &ch)
	if err != nil {
		if seq != 0 { // the record was published before its sync failed: free the slot
			h.forget(sess.ID(), seq)
		}
		switch {
		case errors.Is(err, ErrExited):
			w.WriteHeader(http.StatusGone)
		case errors.Is(err, ErrHookTooLarge):
			w.WriteHeader(http.StatusRequestEntityTooLarge)
		default:
			w.WriteHeader(http.StatusInternalServerError)
		}
		return
	}
	if !decision {
		w.WriteHeader(http.StatusOK)
		return
	}
	timer := time.NewTimer(h.decisionTimeout(r))
	defer timer.Stop()
	select {
	case reply := <-ch:
		writeJSON(w, reply)
	case <-timer.C:
		h.forget(sess.ID(), seq)
		writeJSON(w, deny(OfflineReason))
	case <-r.Context().Done():
		h.forget(sess.ID(), seq)
	}
}

// appendHook journals the hook. For a decision it first claims a reply slot keyed by the seq the
// journal will give the record; the slot is created under the session's append order, so it is
// keyed by the returned seq.
func (h *hookRelay) appendHook(sess *Session, terminal string, body []byte, decision bool, ch *chan []byte) (uint64, error) {
	if !decision {
		return sess.AppendHook(terminal, body)
	}
	c := make(chan []byte, 1)
	*ch = c
	return sess.appendHookWith(terminal, body, func(seq uint64) {
		h.mu.Lock()
		h.waiting[waitKey{sess.ID(), seq}] = c
		h.mu.Unlock()
	})
}

func (h *hookRelay) forget(session string, seq uint64) {
	h.mu.Lock()
	delete(h.waiting, waitKey{session, seq})
	h.mu.Unlock()
}

func (h *hookRelay) decisionTimeout(r *http.Request) time.Duration {
	d := h.timeout
	if s := r.Header.Get(HeaderHookTimeout); s != "" {
		if n, err := strconv.Atoi(s); err == nil && n > 0 {
			d = time.Duration(n) * time.Second
		}
	}
	return min(d, maxDecisionTimeout)
}

func writeJSON(w http.ResponseWriter, body []byte) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(http.StatusOK)
	_, _ = w.Write(body)
}

func bearer(r *http.Request) string {
	const prefix = "Bearer "
	h := r.Header.Get("Authorization")
	if !strings.HasPrefix(h, prefix) {
		return ""
	}
	return strings.TrimPrefix(h, prefix)
}
