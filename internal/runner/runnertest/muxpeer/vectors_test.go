package main

import (
	"bytes"
	"encoding/binary"
	"flag"
	"io"
	"net"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/xtaci/smux"
)

var update = flag.Bool("update", false, "rewrite the recorded vectors")

// The bytes the Rust multiplexer is checked against.
const vectorDir = "../../../../apps/kira-space-gpui/crates/kira-runner-proto/testdata/mux"

func raw(cmd byte, sid uint32, payload []byte) []byte {
	f := []byte{2, cmd, byte(len(payload)), byte(len(payload) >> 8)}
	return append(binary.LittleEndian.AppendUint32(f, sid), payload...)
}

// record runs one script against the Go library and returns every byte it sent. The Rust test
// runs the same script and must send the same bytes.
func record(t *testing.T, client bool) []byte {
	ours, theirs := net.Pipe()
	config := proto.MuxConfig()
	config.KeepAliveDisabled = true
	open := smux.Server
	if client {
		open = smux.Client
	}
	sess, err := open(ours, config)
	if err != nil {
		t.Fatal(err)
	}
	defer sess.Close()

	sent := make(chan byte, 1024)
	go func() {
		buf := make([]byte, 4096)
		for {
			n, err := theirs.Read(buf)
			for _, b := range buf[:n] {
				sent <- b
			}
			if err != nil {
				return
			}
		}
	}()
	var out []byte
	expect := func(n int) {
		for range n {
			select {
			case b := <-sent:
				out = append(out, b)
			case <-time.After(5 * time.Second):
				t.Fatalf("after %x: no more bytes", out)
			}
		}
	}
	feed := func(frame []byte) {
		if _, err := theirs.Write(frame); err != nil {
			t.Fatal(err)
		}
	}
	read := func(s *smux.Stream, n int) {
		if _, err := io.ReadFull(s, make([]byte, n)); err != nil {
			t.Error(err)
		}
	}
	peer := uint32(3)
	if client {
		peer = 2
	}

	s, err := sess.OpenStream() // SYN
	if err != nil {
		t.Fatal(err)
	}
	expect(8)
	if _, err := s.Write([]byte("hello")); err != nil { // PSH
		t.Fatal(err)
	}
	expect(13)
	feed(raw(2, s.ID(), []byte("world")))
	read(s, 5) // first read reports: UPD
	expect(16)
	feed(raw(4, s.ID(), binary.LittleEndian.AppendUint32(binary.LittleEndian.AppendUint32(nil, 5), 262144)))
	if err := s.CloseWrite(); err != nil { // FIN
		t.Fatal(err)
	}
	expect(8)

	feed(raw(0, peer, nil))
	theirsOpened, err := sess.AcceptStream()
	if err != nil {
		t.Fatal(err)
	}
	feed(raw(2, peer, []byte("again")))
	read(theirsOpened, 5) // UPD
	expect(16)
	feed(raw(1, peer, nil))
	if err := theirsOpened.Close(); err != nil { // FIN
		t.Fatal(err)
	}
	expect(8)
	return out
}

func recordNop(t *testing.T) []byte {
	ours, theirs := net.Pipe()
	config := proto.MuxConfig()
	config.KeepAliveInterval = 20 * time.Millisecond
	sess, err := smux.Client(ours, config)
	if err != nil {
		t.Fatal(err)
	}
	defer sess.Close()
	nop := make([]byte, 8)
	if _, err := io.ReadFull(theirs, nop); err != nil {
		t.Fatal(err)
	}
	return nop
}

func TestVectors(t *testing.T) {
	for name, got := range map[string][]byte{"client.bin": record(t, true), "server.bin": record(t, false), "nop.bin": recordNop(t)} {
		path := filepath.Join(vectorDir, name)
		if *update {
			if err := os.WriteFile(path, got, 0o644); err != nil {
				t.Fatal(err)
			}
			continue
		}
		want, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		if !bytes.Equal(got, want) {
			t.Errorf("%s: %x, recorded %x", name, got, want)
		}
	}
}

// The frames the Rust side refuses are refused by the Go library too.
func TestRefusedFrames(t *testing.T) {
	bad := map[string][]byte{
		"SYN with length": raw(0, 8, []byte{0}),
		"FIN with length": raw(1, 8, []byte{0}),
		"NOP with length": raw(3, 0, []byte{0}),
		"UPD of 4 bytes":  raw(4, 8, make([]byte, 4)),
		"version 1":       {1, 3, 0, 0, 0, 0, 0, 0},
		"unknown command": raw(5, 0, nil),
	}
	for name, frame := range bad {
		for _, open := range []func(io.ReadWriteCloser) (*smux.Session, error){proto.NewClientSession, proto.NewServerSession} {
			ours, theirs := net.Pipe()
			sess, err := open(ours)
			if err != nil {
				t.Fatal(err)
			}
			go func() { _, _ = theirs.Write(frame) }()
			_ = sess.SetDeadline(time.Now().Add(2 * time.Second))
			if _, err := sess.AcceptStream(); err == nil || err == smux.ErrTimeout {
				t.Errorf("%s was accepted: %v", name, err)
			}
			_ = sess.Close()
			_ = theirs.Close()
		}
	}
}
