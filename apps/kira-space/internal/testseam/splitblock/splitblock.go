//go:build kiratest

// Package splitblock stands in for the Rust backend over the Go core: it runs the block as the
// program kira-data and hands appwire the far end of its doors.
package splitblock

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"os"
	"os/exec"
	"strings"
	"time"

	goblock "github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/doorwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/doorwire/doorpeer"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam/blocktest"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/client"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
	"github.com/kirathecat/kira-studio/internal/wireschema"
)

// EnvProgram names the kira-data program; set, the backend runs the block there.
const EnvProgram = "KIRA_TEST_DATA_PROGRAM"

const exitWait = 10 * time.Second

// Remote is the block's program, as the core holds it.
type Remote struct {
	program string
	cipher  *secrets.Cipher
	cmd     *exec.Cmd
	conn    *client.Conn
	exited  chan struct{}
}

// New prepares to run program; cipher is the core's, whose key the program gets.
func New(program string, cipher *secrets.Cipher) *Remote {
	return &Remote{program: program, cipher: cipher, exited: make(chan struct{})}
}

// Build starts the program and answers its doors with out; it is appwire.Options.Block.
func (r *Remote) Build(out blockcore.Out) (goblock.Surface, error) {
	core := doorpeer.ServeOut(doorCore(out))
	r.cmd = exec.Command(r.program)
	r.cmd.Stderr = os.Stderr
	stdin, err := r.cmd.StdinPipe()
	if err != nil {
		return goblock.Surface{}, fmt.Errorf("splitblock: %w", err)
	}
	stdout, err := r.cmd.StdoutPipe()
	if err != nil {
		return goblock.Surface{}, fmt.Errorf("splitblock: %w", err)
	}
	if err := r.cmd.Start(); err != nil {
		return goblock.Surface{}, fmt.Errorf("splitblock: start %s: %w", r.program, err)
	}
	r.conn, err = client.Dial(stdout, stdin, client.Options{
		Schema: wireschema.Hash,
		Host: func(ctx context.Context, method string, args json.RawMessage) (any, error) {
			if method == hostcall.AppExit {
				return hostcall.Empty{}, nil
			}
			return core.Host(ctx, method, args)
		},
		Event: func(e client.Event) { deliver(core, out.Events, e) },
	})
	if err != nil {
		_ = r.cmd.Process.Kill()
		_ = r.cmd.Wait()
		return goblock.Surface{}, fmt.Errorf("splitblock: %w", err)
	}
	// Wait closes the pipes, so it runs once the connection read them to the end.
	go func() {
		<-r.conn.Done()
		if err := r.cmd.Wait(); err != nil {
			slog.Error("the data program failed", "scope", "testseam", "err", err)
		}
		close(r.exited)
	}()
	blockIn := goblock.In(doorpeer.CallIn(r.conn))
	blockIn.Life = life{blockIn.Life, r}
	return goblock.Surface{In: blockIn, Engine: r.engine}, nil
}

// deliver applies a door notice, or passes a push event on to the windows.
func deliver(core doorpeer.Core, events interface {
	Emit(string, any)
	EmitTo(string, string, any)
	EmitFocused(string, any)
}, e client.Event) {
	if core.Notice(e.Channel, e.Payload) {
		return
	}
	switch {
	case e.Focused:
		events.EmitFocused(e.Channel, e.Payload)
	case e.Window != "":
		events.EmitTo(e.Window, e.Channel, e.Payload)
	default:
		events.Emit(e.Channel, e.Payload)
	}
}

func doorCore(o blockcore.Out) doorwire.Core {
	return doorwire.Core{
		Settings: o.Settings, Ops: o.Ops, Scripts: o.Scripts, Git: o.Git, Installer: o.Installer, Auth: o.Auth,
		Docker: o.Docker, Tasks: o.Tasks, UserEnv: o.UserEnv, Approvals: o.Approvals, Prompts: o.Prompts,
		DbOps: o.DbOps, Connections: o.Connections, Processes: o.Processes, Events: o.Events,
	}
}

// life adds what only the core knows to Start, and ends the program after Stop.
type life struct {
	in.Life
	r *Remote
}

func (l life) Start(ctx context.Context, a door.LifeStart) (door.Empty, error) {
	a.Home = config.KiraSpaceHome()
	s := l.r.cipher.Status()
	a.Store = door.StoreStatus{
		Available: s.Available, Backend: s.Backend, InsecureFallback: s.InsecureFallback, Reason: s.Reason,
	}
	if s.Available {
		if !s.InsecureFallback {
			return door.Empty{}, errors.New("splitblock: only the development key can be handed over")
		}
		a.Key = door.Secret(base64.StdEncoding.EncodeToString(secrets.DevelopmentKey()))
	}
	return l.Life.Start(ctx, a)
}

func (l life) Stop(ctx context.Context, e door.Empty) (door.Empty, error) {
	out, err := l.Life.Stop(ctx, e)
	l.r.close()
	return out, err
}

// close ends the program as a lost core does.
func (r *Remote) close() {
	_ = r.conn.Close()
	select {
	case <-r.exited:
	case <-time.After(exitWait):
		slog.Error("the data program did not end", "scope", "testseam")
		_ = r.cmd.Process.Kill()
		<-r.exited
	}
}

// engine carries one window stream of the data engine to the program and back.
func (r *Remote) engine(conn bridge.StreamSession, _ bool) {
	up, err := r.conn.Open(bridge.StreamName)
	if err != nil {
		slog.Warn("open the engine stream", "scope", "testseam", "err", err)
		return
	}
	closeStream := func(s sidecar.Stream) {
		if c, ok := s.(io.Closer); ok {
			_ = c.Close()
		}
	}
	defer closeStream(up)
	go func() {
		for {
			frame, err := up.Receive()
			if err != nil || conn.Send(frame) != nil {
				break
			}
		}
		if s, ok := conn.(sidecar.Stream); ok {
			closeStream(s)
		}
	}()
	for {
		frame, err := conn.Receive()
		if err != nil {
			return
		}
		if err := up.Send(frame); err != nil {
			slog.Warn("send on the engine stream", "scope", "testseam", "err", err)
			return
		}
	}
}

// Forward sends the program the block's bound methods and its test calls.
func (r *Remote) Forward(bindings *sidecar.Bindings) {
	forward := func(ctx context.Context, method string, args []json.RawMessage) (any, error) {
		list := make([]any, len(args))
		for i, a := range args {
			list[i] = a
		}
		var result json.RawMessage
		if err := r.conn.Call(ctx, method, list, &result); err != nil {
			return nil, err
		}
		return result, nil
	}
	for _, m := range boundmethods.Of((&goblock.Block{}).Services()) {
		service, _, _ := strings.Cut(m.FullName(), ".")
		bindings.Forward(service, forward)
	}
	// One by one: the other test calls are the core's.
	for _, m := range boundmethods.Of([]any{(*blocktest.Test)(nil)}) {
		bindings.Forward(m.FullName(), forward)
	}
}
