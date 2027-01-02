// Package runnerpeer is a second client of a flow test's runner daemon: only the handshake, Start
// of a pipe session and List, over the runner's own wire, so the tests need none of its code.
package runnerpeer

import (
	"context"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"net"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/fxamacker/cbor/v2"
	"github.com/xtaci/smux"

	"github.com/kirathecat/kira-studio/internal/filelock"
	"github.com/kirathecat/kira-studio/internal/lenframe"
)

// StateFile is what a running daemon keeps in its state folder.
const StateFile = "state.json"

const (
	magic    = "KIRARUN1"
	protocol = 1
	maxFrame = 1 << 20

	typeHello       = 1
	typeHelloAck    = 2
	typeError       = 4
	typeSpawn       = 16
	typeSpawned     = 17
	typeList        = 24
	typeSessionList = 25
)

// Session is one session the runner holds.
type Session struct {
	Session string `cbor:"session"`
	Running bool   `cbor:"running"`
}

type hello struct {
	T           uint   `cbor:"t"`
	Proto       uint   `cbor:"proto"`
	MinProto    uint   `cbor:"minProto"`
	KiraVersion string `cbor:"kiraVersion"`
}

type spawn struct {
	T       uint     `cbor:"t"`
	Req     uint     `cbor:"id"`
	Session string   `cbor:"session"`
	Mode    string   `cbor:"mode"`
	Argv    []string `cbor:"argv"`
}

type list struct {
	T   uint `cbor:"t"`
	Req uint `cbor:"id"`
}

type reply struct {
	T        uint      `cbor:"t"`
	Req      uint      `cbor:"id"`
	Code     string    `cbor:"code"`
	Message  string    `cbor:"message"`
	Sessions []Session `cbor:"sessions"`
}

// LockFree reports whether no daemon holds state's lock. The probe lock is dropped at once.
func LockFree(state string) bool {
	if err := os.MkdirAll(state, 0o700); err != nil {
		return false
	}
	f, ok, err := filelock.TryLock(filepath.Join(state, "lock"))
	if err != nil || !ok {
		return false
	}
	_ = f.Close()
	return true
}

// Conn is a link to one daemon. It is not safe for concurrent use.
type Conn struct {
	mux *smux.Session
	ctl *smux.Stream
	req uint
}

// socket is where the daemon of state listens: a socket whose path is too long moves, and the
// sockpath file then names it.
func socket(state string) string {
	if b, err := os.ReadFile(filepath.Join(state, "sockpath")); err == nil {
		if p := strings.TrimSpace(string(b)); p != "" {
			return p
		}
	}
	return filepath.Join(state, "sock")
}

// Dial connects to the daemon of state. The caller closes the link.
func Dial(ctx context.Context, state string) (*Conn, error) {
	var d net.Dialer
	link, err := d.DialContext(ctx, "unix", socket(state))
	if err != nil {
		return nil, err
	}
	conn, err := open(link)
	if err != nil {
		_ = link.Close()
		return nil, err
	}
	return conn, nil
}

func open(link net.Conn) (*Conn, error) {
	if err := greet(link); err != nil {
		return nil, err
	}
	cfg := smux.DefaultConfig()
	cfg.Version = 2
	mux, err := smux.Client(link, cfg)
	if err != nil {
		return nil, err
	}
	ctl, err := mux.OpenStream()
	if err != nil {
		_ = mux.Close()
		return nil, err
	}
	return &Conn{mux: mux, ctl: ctl}, nil
}

// Close ends the link. Sessions stay in the daemon.
func (c *Conn) Close() error { return c.mux.Close() }

func greet(link net.Conn) error {
	if err := link.SetDeadline(time.Now().Add(10 * time.Second)); err != nil {
		return err
	}
	if _, err := io.WriteString(link, magic); err != nil {
		return err
	}
	if err := write(link, hello{T: typeHello, Proto: protocol, MinProto: protocol, KiraVersion: "test"}); err != nil {
		return err
	}
	ack, err := read(link)
	if err != nil {
		return err
	}
	if ack.T != typeHelloAck {
		return fmt.Errorf("runner handshake: reply %d: %s", ack.T, ack.Message)
	}
	return link.SetDeadline(time.Time{})
}

// StartPipe starts argv as a headless session.
func (c *Conn) StartPipe(ctx context.Context, session string, argv ...string) error {
	c.req++
	_, err := c.call(ctx, spawn{T: typeSpawn, Req: c.req, Session: session, Mode: "pipe", Argv: argv}, typeSpawned)
	return err
}

// List returns every session the runner holds.
func (c *Conn) List(ctx context.Context) ([]Session, error) {
	c.req++
	r, err := c.call(ctx, list{T: typeList, Req: c.req}, typeSessionList)
	return r.Sessions, err
}

func (c *Conn) call(ctx context.Context, request any, want uint) (reply, error) {
	deadline, ok := ctx.Deadline()
	if !ok {
		deadline = time.Now().Add(10 * time.Second)
	}
	if err := c.ctl.SetDeadline(deadline); err != nil {
		return reply{}, err
	}
	if err := write(c.ctl, request); err != nil {
		return reply{}, err
	}
	for {
		r, err := read(c.ctl)
		switch {
		case err != nil:
			return reply{}, err
		case r.Req != c.req:
		case r.T == typeError:
			return reply{}, errors.New("runner error " + r.Code + ": " + r.Message)
		case r.T == want:
			return r, nil
		}
	}
}

func write(w io.Writer, m any) error {
	payload, err := cbor.Marshal(m)
	if err != nil {
		return err
	}
	_, err = w.Write(lenframe.Append(make([]byte, 0, binary.MaxVarintLen32+len(payload)), payload))
	return err
}

// read takes one frame without reading past it: the multiplexer's bytes follow the handshake.
func read(r io.Reader) (reply, error) {
	var out reply
	payload, err := lenframe.Read(r, maxFrame)
	if err != nil {
		return out, err
	}
	return out, cbor.Unmarshal(payload, &out)
}
