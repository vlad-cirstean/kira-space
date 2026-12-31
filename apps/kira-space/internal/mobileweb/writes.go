package mobileweb

import (
	"context"
	"encoding/json"
	"errors"
	"log/slog"
	"net/http"
	"strconv"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// Permission failure codes; the phone names the desktop pane that fixes each.
const (
	codeWriteOff      = string(ipcerr.CodeWriteOff)
	codeAgentInputOff = string(ipcerr.CodeAgentInputOff)
	codeUnavailable   = string(ipcerr.CodeUnavailable)
	maxWriteBody      = 64 << 10
	// writeCallLimit bounds one call; writes detach from the phone's connection so a dropped
	// request cannot abort half way.
	writeCallLimit = 80 * time.Second
	// seenCallLimit bounds the best-effort seen mark an attach makes.
	seenCallLimit = 5 * time.Second
)

type permissionsBody struct {
	Write      bool `json:"write"`
	AgentInput bool `json:"agentInput"`
}

type meBody struct {
	DeviceID    string          `json:"deviceId"`
	Label       string          `json:"label"`
	Permissions permissionsBody `json:"permissions"`
	// AgentInputGlobal is the desktop's global switch, so the phone can say which switch is off.
	AgentInputGlobal bool `json:"agentInputGlobal"`
}

func (s *Server) agentInputGlobal() bool {
	return s.cfg.AgentInputEnabled != nil && s.cfg.AgentInputEnabled()
}

func (s *Server) handleMe(w http.ResponseWriter, _ *http.Request, d repos.MobileDeviceRow) {
	global := s.agentInputGlobal()
	writeJSON(w, http.StatusOK, meBody{
		DeviceID: d.ID, Label: d.Label, AgentInputGlobal: global,
		Permissions: permissionsBody{Write: d.CanWrite, AgentInput: d.CanAgentInput && global},
	})
}

// agentInputRefusal is the 403 body for a device that may not drive agents, and whether it applies.
func (s *Server) agentInputRefusal(dev repos.MobileDeviceRow) (errorBody, bool) {
	if !s.agentInputGlobal() {
		return errorBody{Code: codeAgentInputOff, Reason: "global",
			Message: i18n.T("backend.space.mobileweb.agentInputOffGlobal.body", nil)}, true
	}
	if !dev.CanAgentInput {
		return errorBody{Code: codeAgentInputOff, Reason: "device",
			Message: i18n.T("backend.space.mobileweb.agentInputOffDevice.body", nil)}, true
	}
	return errorBody{}, false
}

// agentInputRefused carries a 403 body out of a writeRoute call.
type agentInputRefused struct{ body errorBody }

func (e agentInputRefused) Error() string { return e.body.Message }

// requirePerm refuses a device lacking the row's permission; agent input also needs the global
// switch.
func (s *Server) requirePerm(rt route, next deviceHandler) deviceHandler {
	return func(w http.ResponseWriter, r *http.Request, dev repos.MobileDeviceRow) {
		switch rt.perm {
		case permWrite:
			if !dev.CanWrite {
				writeErrorT(w, http.StatusForbidden, codeWriteOff, "backend.space.mobileweb.writeOff.body")
				return
			}
		case permAgentInput:
			if body, off := s.agentInputRefusal(dev); off {
				writeJSON(w, http.StatusForbidden, body)
				return
			}
		}
		next(w, r, dev)
	}
}

func (s *Server) writeLimit(rt route, next deviceHandler) deviceHandler {
	return func(w http.ResponseWriter, r *http.Request, dev repos.MobileDeviceRow) {
		limiter := s.writeRate
		if rt.kind == kindUpgrade {
			limiter = s.attachRate
		}
		if !limiter.allow(dev.ID) {
			writeRateLimited(w)
			return
		}
		next(w, r, dev)
	}
}

type auditKey struct{}

// auditFields collects ids for audit; never message text or keystrokes.
type auditFields struct {
	mu sync.Mutex
	kv []any
}

func auditAdd(r *http.Request, kv ...any) {
	if f, ok := r.Context().Value(auditKey{}).(*auditFields); ok {
		f.mu.Lock()
		f.kv = append(f.kv, kv...)
		f.mu.Unlock()
	}
}

// markSeen clears the unseen marker; failure only logs.
func (s *Server) markSeen(ctx context.Context, device, sessionID string) {
	if s.cfg.Writer == nil {
		return
	}
	ctx, cancel := context.WithTimeout(context.WithoutCancel(ctx), seenCallLimit)
	defer cancel()
	if _, err := s.cfg.Writer.MarkSessionSeen(ctx, adewire.MarkSessionSeenArgs{SessionID: sessionID}); err != nil {
		slog.Warn("mobileweb: mark session seen", "scope", "mobileweb", "device", device, "err", err)
	}
}

func logWrite(device, action string, kv ...any) {
	audit := slog.With("scope", "mobileweb", "device", device, "action", action)
	audit.Info("mobileweb: write", kv...)
}

func (s *Server) audited(rt route, next deviceHandler) deviceHandler {
	return func(w http.ResponseWriter, r *http.Request, dev repos.MobileDeviceRow) {
		f := &auditFields{}
		rec := newRecorder(w, false)
		r = r.WithContext(context.WithValue(r.Context(), auditKey{}, f))
		next(rec, r, dev)
		f.mu.Lock()
		defer f.mu.Unlock()
		logWrite(dev.ID, rt.action, append(f.kv, "status", rec.status)...)
	}
}

func decodeBody(w http.ResponseWriter, r *http.Request, v any) bool {
	r.Body = http.MaxBytesReader(w, r.Body, maxWriteBody)
	dec := json.NewDecoder(r.Body)
	dec.DisallowUnknownFields()
	if err := dec.Decode(v); err != nil {
		writeErrorT(w, http.StatusBadRequest, string(ipcerr.CodeBadRequest), "backend.space.mobileweb.invalidBody.body")
		return false
	}
	return true
}

// writeRoute runs one Writer method detached from the phone's connection.
func writeRoute[Req, Res any](s *Server, call func(ctx context.Context, wr Writer, r *http.Request, req Req) (Res, error)) deviceHandler {
	return func(w http.ResponseWriter, r *http.Request, _ repos.MobileDeviceRow) {
		if s.cfg.Writer == nil {
			writeErrorT(w, http.StatusServiceUnavailable, codeUnavailable, "backend.space.mobileweb.changesUnavailable.body")
			return
		}
		var req Req
		if !decodeBody(w, r, &req) {
			return
		}
		ctx, cancel := context.WithTimeout(context.WithoutCancel(r.Context()), writeCallLimit)
		defer cancel()
		res, err := call(ctx, s.cfg.Writer, r, req)
		if err != nil {
			writeServiceError(w, err)
			return
		}
		writeJSON(w, http.StatusOK, res)
	}
}

type empty struct{}

var errStatusFields = errors.New("taskId and status are required")

// taskStatusRequest is a status set by hand, empty to clear it: a label only, so it needs the write
// flag alone. status is a pointer so a body without it is refused.
type taskStatusRequest struct {
	TaskID string  `json:"taskId"`
	Status *string `json:"status"`
}

type taskStatusResult struct {
	TaskID string `json:"taskId"`
	Status string `json:"status"`
}

func (s *Server) handleTaskStatus(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, req taskStatusRequest) (taskStatusResult, error) {
		if req.TaskID == "" || req.Status == nil {
			return taskStatusResult{}, badRequest(errStatusFields)
		}
		auditAdd(r, "task", req.TaskID, "status", *req.Status)
		t, err := wr.SetTaskStatus(ctx, req.TaskID, *req.Status)
		return taskStatusResult{TaskID: t.ID, Status: t.Status}, err
	})(w, r, d)
}

// taskDoneRequest marks a task done or open again; done is a pointer so a body without it is
// refused.
type taskDoneRequest struct {
	TaskID string `json:"taskId"`
	Done   *bool  `json:"done"`
}

type taskDoneResult struct {
	TaskID string `json:"taskId"`
	Done   bool   `json:"done"`
}

var errDoneFields = errors.New("taskId and done are required")

func (s *Server) handleTaskDone(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, req taskDoneRequest) (taskDoneResult, error) {
		if req.TaskID == "" || req.Done == nil {
			return taskDoneResult{}, badRequest(errDoneFields)
		}
		auditAdd(r, "task", req.TaskID, "done", strconv.FormatBool(*req.Done))
		t, err := wr.SetTaskDone(ctx, req.TaskID, *req.Done)
		return taskDoneResult{TaskID: t.ID, Done: t.Done}, err
	})(w, r, d)
}

func (s *Server) handleSandboxAck(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, req adewire.AckSandboxDenialArgs) (empty, error) {
		if req.TaskID == "" {
			return empty{}, badRequest(errors.New("taskId is required"))
		}
		auditAdd(r, "task", req.TaskID, "sandbox-ack")
		return empty{}, wr.AckSandboxDenial(ctx, req)
	})(w, r, d)
}

func (s *Server) handleAttachWorktree(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, req adewire.AttachWorktreeArgs) (empty, error) {
		if req.TaskID == "" || req.CodeRepoID == "" || req.Path == "" {
			return empty{}, badRequest(errors.New("taskId, codeRepoId and path are required"))
		}
		auditAdd(r, "task", req.TaskID, "worktree-attach")
		return empty{}, wr.AttachWorktree(ctx, req)
	})(w, r, d)
}

type sendRequest struct {
	Message string `json:"message"`
}

type takeOverRequest struct{}

func badRequest(err error) error { return ipcerr.BadRequest(err.Error()) }

func (s *Server) handleLaterAdd(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, req adewire.CaptureTaskArgs) (adewire.Task, error) {
		t, err := wr.CaptureTask(ctx, req)
		if err == nil {
			auditAdd(r, "task", t.ID)
		}
		return t, err
	})(w, r, d)
}

func (s *Server) handleShelfMove(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, req adewire.ShelveTaskArgs) (empty, error) {
		auditAdd(r, "task", req.TaskID, "shelf", req.Shelf)
		return empty{}, wr.ShelveTask(ctx, req)
	})(w, r, d)
}

func (s *Server) handleSessionSend(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, req sendRequest) (empty, error) {
		id := r.PathValue("id")
		auditAdd(r, "session", id)
		return empty{}, wr.Send(ctx, adewire.SendArgs{SessionID: id, Message: req.Message})
	})(w, r, d)
}

type reviewReplyResult struct {
	Comment gitsession.CommentEntry `json:"comment"`
}

type reviewSendRequest struct {
	BranchID string `json:"branchId"`
}

func (s *Server) handleReviewCommentState(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, req adewire.ReviewCommentStateArgs) (empty, error) {
		if req.BranchID == "" || req.ID == "" || req.State == "" {
			return empty{}, badRequest(errors.New("branchId, id and state are required"))
		}
		auditAdd(r, "branch", req.BranchID, "comment", req.ID, "state", req.State)
		return empty{}, wr.SetReviewCommentState(ctx, req)
	})(w, r, d)
}

func (s *Server) handleReviewCommentReply(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, req adewire.ReviewCommentReplyArgs) (reviewReplyResult, error) {
		if req.BranchID == "" || req.ID == "" {
			return reviewReplyResult{}, badRequest(errors.New("branchId and id are required"))
		}
		auditAdd(r, "branch", req.BranchID, "comment", req.ID)
		c, err := wr.ReplyReviewComment(ctx, req)
		return reviewReplyResult{Comment: c}, err
	})(w, r, d)
}

func (s *Server) handleReviewSend(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, req reviewSendRequest) (adewire.ForwardReviewResult, error) {
		if req.BranchID == "" {
			return adewire.ForwardReviewResult{}, badRequest(errors.New("branchId is required"))
		}
		auditAdd(r, "branch", req.BranchID)
		return wr.SendReviewComments(ctx, req.BranchID)
	})(w, r, d)
}

// taskStartRequest names the task whose orchestrator starts.
type taskStartRequest struct {
	TaskID string `json:"taskId"`
}

func (s *Server) handleTaskStart(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, req taskStartRequest) (LaunchResult, error) {
		if req.TaskID == "" {
			return LaunchResult{}, badRequest(errors.New("taskId is required"))
		}
		auditAdd(r, "task", req.TaskID, "start")
		return wr.StartTask(ctx, req.TaskID)
	})(w, r, d)
}

func (s *Server) handleSessionTakeOver(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	writeRoute(s, func(ctx context.Context, wr Writer, r *http.Request, _ takeOverRequest) (LaunchResult, error) {
		id := r.PathValue("id")
		auditAdd(r, "session", id)
		return wr.TakeOver(ctx, adewire.TakeOverArgs{SessionID: id, StopIfRunning: true})
	})(w, r, d)
}

func (s *Server) handleTerminal(w http.ResponseWriter, r *http.Request, d repos.MobileDeviceRow) {
	if s.cfg.Terminals == nil {
		writeErrorT(w, http.StatusServiceUnavailable, codeUnavailable, "backend.space.mobileweb.terminalsUnavailable.body")
		return
	}
	id := r.PathValue("id")
	logWrite(d.ID, "terminal.attach", "session", id)
	var seen sync.Once
	s.cfg.Terminals.Serve(w, r, d, id, func() bool {
		row, found, err := s.cfg.Devices.ByID(d.ID)
		ok := err == nil && found && row.RevokedAt == nil && row.ExpiresAt > s.cfg.Now().UnixMilli() && row.CanAgentInput && s.agentInputGlobal()
		if ok {
			seen.Do(func() { go s.markSeen(r.Context(), d.ID, id) })
		}
		return ok
	})
}
