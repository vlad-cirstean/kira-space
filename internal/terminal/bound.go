package terminal

import (
	"context"
	"errors"
	"slices"

	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// BoundService is separate from Service because Service also exports OpenWithCoalescedOutput and
// positional Write/Resize/Close, which embedding would bind too.
type BoundService struct {
	Emit     appevent.Emitter
	Registry *Registry
	// ComposeAgent is a func field, not a method: only methods are bound.
	ComposeAgent func(terminalID, cwd, command string) (string, []string, error)
	// InHost reports an agent launch whose folder lives in a host: its cwd is not checked here.
	InHost func(terminalID string) bool
	// AbortAgent undoes ComposeAgent's persisted effects when Open fails after a compose; set
	// together with it.
	AbortAgent func(terminalID string)
	// AgentStarted, when set, gets the shell pid once a composed agent launch runs, for the sandbox
	// watch.
	AgentStarted func(terminalID string, pid int)
	// OnInput, when set, gets the bytes the owner typed or pasted once the pty took them.
	OnInput func(terminalID string, data []byte)
	// AgentExited, when set, gets how a composed agent session ended: its exit code and what
	// closed it (CauseNone: the process ended by itself).
	AgentExited func(terminalID string, code int, cause CloseCause)
	// Arbiter, when set, decides who drives an agent session's input and size and sees its output.
	Arbiter Arbiter
	// Scripts, when set, records script launches and how the session ended. A field so nothing new
	// is bound.
	Scripts ScriptLauncher
	Agent   harness.Selector
}

type ScriptLaunch struct {
	RunID   string
	Cwd     string
	Command string
	Env     []string
}

type ScriptLauncher interface {
	// Begin loads the script, prepares its folder and records a running run; launchToken is a
	// confirmed run dialog's single-use token.
	Begin(scriptID, terminalID, launchToken string) (ScriptLaunch, error)
	// BeginAgent consumes an agent launch's single-use token and returns the env the host holds.
	BeginAgent(token, command, terminalID string) ([]string, error)
	Failed(runID string, err error)
	Exited(terminalID string, code int, cause CloseCause)
	// Output sees each chunk on the reader goroutine; it must not block.
	Output(terminalID string, b []byte)
}

// Arbiter lets one other party take over an agent terminal's input and size from its window.
type Arbiter interface {
	// Opened runs after an agent session spawned, with the window's size.
	Opened(terminalID string, cols, rows int)
	// Output sees each chunk on the reader goroutine; it must not block.
	Output(terminalID string, b []byte)
	Exited(terminalID string)
	AllowWrite(terminalID string) bool
	// AllowResize reports whether the window's size reaches the pty; the arbiter records it either
	// way.
	AllowResize(terminalID string, cols, rows int) bool
}

// svc builds the Service per call: a stateless pair of pointers.
func (b *BoundService) svc() *Service {
	return &Service{Emit: b.Emit, Registry: b.Registry, OnInput: b.OnInput}
}

// A package function, not a method: every exported method is bound, promoted ones included, so a
// bound Shutdown lets any window close all terminals.
func ShutdownBound(b *BoundService) {
	b.Registry.CloseAll()
}

// DefaultCwdResult is DefaultCwd's wire shape; Path is "" when $HOME is unresolved, which must not
// fail boot.
type DefaultCwdResult struct {
	Path string `json:"path"`
}

func (b *BoundService) DefaultCwd() DefaultCwdResult {
	return DefaultCwdResult{Path: DefaultCwd()}
}

type OpenResult struct {
	Shell string `json:"shell"`
}

type WriteArgs struct {
	TerminalID string `json:"terminalId"`
	// Data is base64: keystrokes are not always valid UTF-8 (paste, Alt-meta, mouse reports).
	Data string `json:"data"`
}

type ResizeArgs struct {
	TerminalID string `json:"terminalId"`
	Cols       int    `json:"cols"`
	Rows       int    `json:"rows"`
}

type CloseArgs struct {
	TerminalID string `json:"terminalId"`
}

func (b *BoundService) beginAgent(args OpenArgs) ([]string, error) {
	if b.Scripts == nil {
		return nil, ipcerr.Contract("agent launch tokens are not available")
	}
	return b.Scripts.BeginAgent(args.AgentLaunchToken, args.Command, args.TerminalID)
}

// Open validates args, spawns a session and returns its shell path; terminalId is client-supplied
// so the renderer subscribes before it returns. The cwd check is no trust boundary (the shell can
// `cd` anywhere): it turns a stale path into E_BAD_REQUEST.
func (b *BoundService) Open(args OpenArgs) (OpenResult, error) {
	if err := validateOpen(args, args.LaunchKind == LaunchKindAgent && b.InHost != nil && b.InHost(args.TerminalID)); err != nil {
		return OpenResult{}, err
	}
	agent := args.LaunchKind == LaunchKindAgent
	if err := b.requireAgent(agent); err != nil {
		return OpenResult{}, err
	}

	var scriptRun string
	var scriptEnv []string
	if args.ScriptID != "" {
		if b.Scripts == nil {
			return OpenResult{}, ipcerr.Contract("scripts are not available")
		}
		launch, err := b.Scripts.Begin(args.ScriptID, args.TerminalID, args.ScriptLaunchToken)
		if err != nil {
			return OpenResult{}, err
		}
		scriptRun = launch.RunID
		args.Cwd, args.Command, scriptEnv = launch.Cwd, launch.Command, launch.Env
		if len(args.Command) > MaxCommandBytes {
			b.Scripts.Failed(scriptRun, errors.New("command is too long"))
			return OpenResult{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.core.terminal.commandTooLong.body", nil)
		}
	}

	if args.AgentLaunchToken != "" {
		var err error
		if scriptEnv, err = b.beginAgent(args); err != nil {
			return OpenResult{}, err
		}
	}

	command, env := args.Command, scriptEnv
	composedAgent := agent && b.ComposeAgent != nil
	if composedAgent {
		composed, composedEnv, err := b.ComposeAgent(args.TerminalID, args.Cwd, command)
		if err != nil {
			b.releaseAgentLaunch(args, scriptRun)
			return OpenResult{}, ipcerr.BadRequest(err.Error())
		}
		// Composing can grow the command past what ValidateOpen checked, so the bound is rechecked.
		if len(composed) > MaxCommandBytes {
			b.abortAgent(args.TerminalID)
			b.releaseAgentLaunch(args, scriptRun)
			return OpenResult{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.core.terminal.commandTooLong.body", nil)
		}
		command, env = composed, append(slices.Clone(scriptEnv), composedEnv...)
	}

	tap, onExit := b.outputTaps(agent, scriptRun != "", args.TerminalID)
	onEnd := b.exitHook(args, scriptRun, composedAgent)
	sess, err := b.svc().OpenWithCoalescedOutput(OpenParams{
		ID:        args.TerminalID,
		WindowKey: args.WindowKey,
		Cwd:       args.Cwd,
		Cols:      uint16(args.Cols),
		Rows:      uint16(args.Rows),
		Command:   command,
		Env:       env,
		Agent:     agent,
		Script:    scriptRun != "",
		RunID:     scriptRun,
		OnEnd:     onEnd,
	}, args.WindowKey, args.TerminalID, tap, onExit)
	if err != nil {
		b.releaseAgentLaunch(args, scriptRun)
		if composedAgent {
			b.abortAgent(args.TerminalID)
		}
		if scriptRun != "" {
			b.Scripts.Failed(scriptRun, err)
		}
		if errors.Is(err, ErrDuplicateSession) {
			return OpenResult{}, ipcerr.Contract("terminalId is already open")
		}
		if errors.Is(err, ErrRegistryClosed) {
			return OpenResult{}, ipcerr.T(ipcerr.CodeConflict, "backend.core.docker.edit.terminalWindowClosing.body", nil)
		}
		return OpenResult{}, ipcerr.InternalErr(err)
	}

	b.opened(args, sess, agent, composedAgent)
	return OpenResult{Shell: sess.Shell()}, nil
}

func (b *BoundService) opened(args OpenArgs, sess *Session, agent, composedAgent bool) {
	if agent && b.Arbiter != nil {
		b.Arbiter.Opened(args.TerminalID, args.Cols, args.Rows)
	}
	if composedAgent && b.AgentStarted != nil {
		b.AgentStarted(args.TerminalID, sess.PID())
	}
}

// exitHook reports a script or Continue in terminal session's end to the launcher, and a composed
// agent session's end to AgentExited; nil otherwise.
func (b *BoundService) exitHook(args OpenArgs, scriptRun string, composedAgent bool) func(int, CloseCause) {
	scripted := scriptRun != "" || args.AgentLaunchToken != ""
	watched := composedAgent && b.AgentExited != nil
	if !scripted && !watched {
		return nil
	}
	id := args.TerminalID
	return func(code int, cause CloseCause) {
		if watched {
			b.AgentExited(id, code, cause)
		}
		if scripted {
			b.Scripts.Exited(id, code, cause)
		}
	}
}

// releaseAgentLaunch removes the per-run files of a launch whose session never started.
func (b *BoundService) releaseAgentLaunch(args OpenArgs, scriptRun string) {
	if args.AgentLaunchToken != "" && scriptRun == "" {
		b.Scripts.Exited(args.TerminalID, 0, CauseUser)
	}
}

// outputTaps builds the reader tap and exit hook for an agent session (arbiter) and a script
// session (run tail).
func (b *BoundService) outputTaps(agent, script bool, id string) (tap func([]byte), onExit func()) {
	if agent && b.Arbiter != nil {
		tap = func(data []byte) { b.Arbiter.Output(id, data) }
		onExit = func() { b.Arbiter.Exited(id) }
	}
	if script {
		agentTap := tap
		tap = func(data []byte) {
			if agentTap != nil {
				agentTap(data)
			}
			b.Scripts.Output(id, data)
		}
	}
	return tap, onExit
}

func (b *BoundService) abortAgent(terminalID string) {
	if b.AbortAgent != nil {
		b.AbortAgent(terminalID)
	}
}

// Write decodes args.Data for the pty; a no-op for an id with no live session.
func (b *BoundService) Write(args WriteArgs) error {
	if b.Arbiter != nil && !b.Arbiter.AllowWrite(args.TerminalID) {
		return nil
	}
	return b.svc().Write(args.TerminalID, args.Data)
}

// Resize applies cols/rows to the pty; a no-op for an id with no live session.
func (b *BoundService) Resize(args ResizeArgs) error {
	if b.Arbiter != nil && ValidDim(args.Cols) && ValidDim(args.Rows) && !b.Arbiter.AllowResize(args.TerminalID, args.Cols, args.Rows) {
		return nil
	}
	return b.svc().Resize(args.TerminalID, args.Cols, args.Rows)
}

func (b *BoundService) Close(args CloseArgs) error {
	return b.svc().Close(args.TerminalID)
}

func (b *BoundService) requireAgent(agent bool) error {
	if !agent {
		return nil
	}
	_, err := b.Agent.Active().Locate(context.Background(), "")
	return err
}

type HoldArgs struct {
	TerminalID string `json:"terminalId"`
}

type HoldResult struct {
	End  int64 `json:"end"`  // bytes emitted to the owner so far
	Live bool  `json:"live"` // false: no live session, nothing held
}

type AdoptArgs struct {
	TerminalID string `json:"terminalId"`
	WindowKey  string `json:"windowKey"`
}

// Hold stops terminalId's output going to its window and buffers it before a move; a second Hold is
// E_CONTRACT.
func (b *BoundService) Hold(args HoldArgs) (HoldResult, error) {
	if args.TerminalID == "" {
		return HoldResult{}, ipcerr.Required("terminalId")
	}
	end, live, err := b.Registry.Hold(args.TerminalID)
	if err != nil {
		return HoldResult{}, ipcerr.Contract("%s", err.Error())
	}
	return HoldResult{End: end, Live: live}, nil
}

// Adopt makes the window the terminal's output target and returns what was held; no hold is
// E_CONTRACT.
func (b *BoundService) Adopt(args AdoptArgs) (AdoptResult, error) {
	if args.TerminalID == "" {
		return AdoptResult{}, ipcerr.Required("terminalId")
	}
	if args.WindowKey == "" {
		return AdoptResult{}, ipcerr.Required("windowKey")
	}
	res, err := b.Registry.Adopt(args.TerminalID, args.WindowKey)
	if err != nil {
		return AdoptResult{}, ipcerr.Contract("%s", err.Error())
	}
	return res, nil
}

// Claim gives a reattached terminal (no owning window after a restart) to the window and returns
// what it held. A terminal another window owns is E_CONTRACT.
func (b *BoundService) Claim(args AdoptArgs) (AdoptResult, error) {
	if args.TerminalID == "" {
		return AdoptResult{}, ipcerr.Required("terminalId")
	}
	if args.WindowKey == "" {
		return AdoptResult{}, ipcerr.Required("windowKey")
	}
	if !b.Registry.Reown(args.TerminalID, "", args.WindowKey) {
		return AdoptResult{}, ipcerr.Contract("terminal %s is not waiting for a window", args.TerminalID)
	}
	return b.Adopt(args)
}

// Release ends a hold in the window that held it, replaying the buffer there; a no-op for an unheld
// terminal.
func (b *BoundService) Release(args HoldArgs) error {
	if args.TerminalID == "" {
		return ipcerr.Required("terminalId")
	}
	b.Registry.Release(args.TerminalID)
	return nil
}
