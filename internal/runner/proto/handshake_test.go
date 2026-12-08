package proto

import (
	"bytes"
	"context"
	"errors"
	"io"
	"net"
	"testing"
	"time"
)

type nopCloser struct {
	io.Reader
	io.Writer
}

func (nopCloser) Close() error { return nil }

var testInfo = ServerInfo{Proto: 1, RunnerVersion: "0.3.32", Host: HostInfo{OS: "linux", Arch: "amd64"}}

func handshakePair(t *testing.T, hello Hello, info ServerInfo) (*HelloAck, error, *Hello, error) {
	t.Helper()
	c, s := net.Pipe()
	defer c.Close()
	defer s.Close()
	ctx := t.Context()
	type srvRes struct {
		h   *Hello
		err error
	}
	ch := make(chan srvRes, 1)
	go func() {
		h, err := ServerHandshake(ctx, s, info)
		ch <- srvRes{h, err}
	}()
	ack, cerr := ClientHandshake(ctx, c, hello)
	c.Close() // a client that never spoke leaves the server at EOF
	sr := <-ch
	return ack, cerr, sr.h, sr.err
}

// Version negotiation: the runner speaks one proto, the client a range.
func TestHandshakeNegotiation(t *testing.T) {
	cases := []struct {
		name         string
		hello        Hello
		runner       uint
		wantReject   bool
		wantClientIs error
	}{
		{name: "same proto", hello: Hello{Proto: 1, MinProto: 1}, runner: 1},
		{name: "client newer, runner in range", hello: Hello{Proto: 2, MinProto: 1}, runner: 1},
		{name: "client newer, runner below range", hello: Hello{Proto: 99, MinProto: 2}, runner: 1, wantReject: true},
		{name: "client older, runner above", hello: Hello{Proto: 1, MinProto: 1}, runner: 3, wantReject: true},
		{name: "client min above runner", hello: Hello{Proto: 3, MinProto: 2}, runner: 1, wantReject: true},
		{name: "client range inverted", hello: Hello{Proto: 1, MinProto: 2}, runner: 1, wantClientIs: ErrBadHello},
		{name: "client min zero", hello: Hello{Proto: 1, MinProto: 0}, runner: 1, wantClientIs: ErrBadHello},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			info := testInfo
			info.Proto = c.runner
			ack, cerr, h, serr := handshakePair(t, c.hello, info)
			switch {
			case c.wantClientIs != nil:
				if !errors.Is(cerr, c.wantClientIs) {
					t.Fatalf("client err %v", cerr)
				}
			case c.wantReject:
				var cr, sr *RejectError
				if !errors.As(cerr, &cr) || !errors.As(serr, &sr) {
					t.Fatalf("client %v server %v", cerr, serr)
				}
				if cr.Supported != [2]uint{c.runner, c.runner} {
					t.Fatalf("supported %v", cr.Supported)
				}
			default:
				if cerr != nil || serr != nil || ack.Proto != c.runner || h.Proto != c.hello.Proto {
					t.Fatalf("client %v server %v ack %+v", cerr, serr, ack)
				}
				if ack.Host.OS != "linux" || ack.RunnerVersion != "0.3.32" {
					t.Fatalf("ack %+v", ack)
				}
			}
		})
	}
}

func TestHandshakeBadMagic(t *testing.T) {
	_, err := ServerHandshake(t.Context(), nopCloser{bytes.NewReader([]byte("GET / HTTP/1.1\r\n")), io.Discard}, testInfo)
	if !errors.Is(err, ErrBadMagic) {
		t.Fatal(err)
	}
}

func TestHandshakeStallReturns(t *testing.T) {
	c, s := net.Pipe() // peer never answers
	defer s.Close()
	ctx, cancel := context.WithTimeout(t.Context(), 100*time.Millisecond)
	defer cancel()
	go io.Copy(io.Discard, s)
	start := time.Now()
	_, err := ClientHandshake(ctx, c, Hello{Proto: 1, MinProto: 1})
	if !errors.Is(err, context.DeadlineExceeded) || time.Since(start) > 2*time.Second {
		t.Fatalf("err %v after %v", err, time.Since(start))
	}
	if _, werr := c.Write([]byte("x")); werr == nil {
		t.Fatal("link left open after stalled handshake")
	}
}

func FuzzHandshake(f *testing.F) {
	for _, s := range seedFrames(f) {
		f.Add(append([]byte(Magic), s...))
		f.Add(s)
	}
	f.Add([]byte(Magic))
	f.Add([]byte("KIRARUN2"))
	f.Fuzz(func(t *testing.T, data []byte) {
		ctx, cancel := context.WithTimeout(t.Context(), 5*time.Second)
		defer cancel()
		var out bytes.Buffer
		h, err := ServerHandshake(ctx, nopCloser{bytes.NewReader(data), &out}, testInfo)
		if ctx.Err() != nil {
			t.Fatalf("handshake hung on %x", data)
		}
		if err == nil && !h.Supports(testInfo.Proto) {
			t.Fatalf("accepted hello %+v the runner does not support", h)
		}
		// Replies the client side must also survive.
		_, _ = ClientHandshake(ctx, nopCloser{bytes.NewReader(data), io.Discard}, Hello{Proto: 1, MinProto: 1})
		if ctx.Err() != nil {
			t.Fatalf("client handshake hung on %x", data)
		}
	})
}
