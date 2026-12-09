package proto

import (
	"context"
	"errors"
	"fmt"
	"io"
	"time"
)

// Magic opens every link, before any frame.
const Magic = "KIRARUN1"

// CurrentProto is the proto this build speaks. Bump only on a breaking change.
const CurrentProto uint = 1

// HandshakeTimeout bounds a handshake whose context has no earlier deadline.
const HandshakeTimeout = 10 * time.Second

var (
	ErrBadMagic = errors.New("runner proto: bad magic, peer is not a kira runner")
	ErrBadHello = errors.New("runner proto: invalid hello")
)

// RejectError is a refused handshake: the runner's HelloReject on the client side, the one sent on
// the server side.
type RejectError struct {
	Reason    string
	Supported [2]uint
}

func (e *RejectError) Error() string {
	return fmt.Sprintf("runner handshake rejected: %s (runner speaks proto %d-%d)", e.Reason, e.Supported[0], e.Supported[1])
}

// ServerInfo is what a runner answers a Hello with. Proto is the one proto it speaks.
type ServerInfo struct {
	Proto         uint
	RunnerVersion string
	Host          HostInfo
}

// Supports reports whether a client speaking [MinProto, Proto] can talk proto p.
func (h *Hello) Supports(p uint) bool {
	return h.MinProto >= 1 && h.MinProto <= h.Proto && h.MinProto <= p && p <= h.Proto
}

// guard closes link when ctx ends, so a stalled peer cannot hang a handshake. The returned func
// stops the watch and reports whether the handshake finished before ctx did.
func guard(ctx context.Context, link io.Closer) (context.Context, func() bool) {
	ctx, cancel := context.WithTimeout(ctx, HandshakeTimeout)
	stop := context.AfterFunc(ctx, func() { _ = link.Close() })
	return ctx, func() bool { ok := stop(); cancel(); return ok }
}

// ClientHandshake runs the desktop side. On a refusal it returns *RejectError; on a stall it
// closes link and returns the context error.
func ClientHandshake(ctx context.Context, link io.ReadWriteCloser, hello Hello) (*HelloAck, error) {
	if hello.MinProto < 1 || hello.MinProto > hello.Proto {
		return nil, fmt.Errorf("%w: proto range %d-%d", ErrBadHello, hello.MinProto, hello.Proto)
	}
	ctx, done := guard(ctx, link)
	ack, err := clientHandshake(link, &hello)
	if !done() {
		return nil, fmt.Errorf("runner handshake: %w", errors.Join(ctx.Err(), err))
	}
	return ack, err
}

func clientHandshake(link io.ReadWriter, hello *Hello) (*HelloAck, error) {
	if _, err := io.WriteString(link, Magic); err != nil {
		return nil, err
	}
	if err := WriteFrame(link, hello); err != nil {
		return nil, err
	}
	reply, err := ReadFrame(link)
	if err != nil {
		return nil, fmt.Errorf("read hello reply: %w", err)
	}
	switch m := reply.(type) {
	case *HelloAck:
		if !hello.Supports(m.Proto) {
			return nil, fmt.Errorf("%w: runner answered proto %d outside %d-%d", ErrBadHello, m.Proto, hello.MinProto, hello.Proto)
		}
		return m, nil
	case *HelloReject:
		return nil, &RejectError{Reason: m.Reason, Supported: m.Supported}
	case *Error:
		return nil, m
	default:
		return nil, fmt.Errorf("%w: unexpected reply type %d", ErrBadHello, Type(reply))
	}
}

// ServerHandshake runs the runner side and returns the client's Hello once it is accepted. A
// refused Hello is answered with HelloReject and returned as *RejectError. Bad magic gets no reply.
func ServerHandshake(ctx context.Context, link io.ReadWriteCloser, info ServerInfo) (*Hello, error) {
	ctx, done := guard(ctx, link)
	hello, err := serverHandshake(link, info)
	if !done() {
		return nil, fmt.Errorf("runner handshake: %w", errors.Join(ctx.Err(), err))
	}
	return hello, err
}

func serverHandshake(link io.ReadWriter, info ServerInfo) (*Hello, error) {
	magic := make([]byte, len(Magic))
	if _, err := io.ReadFull(link, magic); err != nil {
		return nil, fmt.Errorf("read magic: %w", err)
	}
	if string(magic) != Magic {
		return nil, ErrBadMagic
	}
	m, err := ReadFrame(link)
	var unknown *UnknownTypeError
	if errors.As(err, &unknown) {
		_ = WriteFrame(link, unknown.Reply())
		return nil, err
	}
	if err != nil {
		return nil, fmt.Errorf("read hello: %w", err)
	}
	hello, ok := m.(*Hello)
	if !ok {
		_ = WriteFrame(link, &Error{Code: CodeUnsupported, Message: "expected Hello"})
		return nil, fmt.Errorf("%w: first frame is type %d", ErrBadHello, Type(m))
	}
	if hello.MinProto < 1 || hello.MinProto > hello.Proto {
		return nil, reject(link, "invalid proto range", info.Proto)
	}
	if !hello.Supports(info.Proto) {
		return nil, reject(link, fmt.Sprintf("runner version %s not supported", info.RunnerVersion), info.Proto)
	}
	ack := &HelloAck{Proto: info.Proto, RunnerVersion: info.RunnerVersion, Host: info.Host}
	if err := WriteFrame(link, ack); err != nil {
		return nil, err
	}
	return hello, nil
}

func reject(link io.Writer, reason string, proto uint) error {
	rej := &HelloReject{Reason: reason, Supported: [2]uint{proto, proto}}
	if err := WriteFrame(link, rej); err != nil {
		return errors.Join(&RejectError{Reason: reason, Supported: rej.Supported}, err)
	}
	return &RejectError{Reason: reason, Supported: rej.Supported}
}
