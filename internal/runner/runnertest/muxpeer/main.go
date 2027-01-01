// Command muxpeer is the Go end of the Rust runner crates' tests: a smux session with the runner's
// own configuration, driven by line commands on the control stream, or with -journal a read of a
// folder the Rust journal wrote.
package main

import (
	"bufio"
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"flag"
	"fmt"
	"io"
	"net"
	"os"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/runnertest"
	"github.com/xtaci/smux"
)

func main() {
	sock := flag.String("sock", "", "unix socket path")
	role := flag.String("role", "server", "smux role: server or client")
	fault := flag.String("fault", "", "fault on bytes this side writes: cut, truncate or flip")
	after := flag.Int("after", 0, "bytes written before the fault fires")
	handshake := flag.Bool("handshake", false, "run the link handshake before the mux")
	dir := flag.String("journal", "", "journal folder to read instead of a link")
	segment := flag.Int64("segment", 0, "journal segment size")
	retain := flag.Int64("retain", 0, "journal output retention")
	flag.Parse()
	var err error
	if *dir != "" {
		err = readJournal(*dir, *segment, *retain)
	} else {
		err = run(*sock, *role, *fault, *after, *handshake)
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, "muxpeer:", err)
		os.Exit(1)
	}
}

func run(sock, role, fault string, after int, handshake bool) error {
	conn, err := net.Dial("unix", sock)
	if err != nil {
		return err
	}
	var link io.ReadWriteCloser = conn
	if fault != "" {
		kind := map[string]runnertest.Kind{
			"cut": runnertest.KindCut, "truncate": runnertest.KindTruncate, "flip": runnertest.KindFlip,
		}[fault]
		link = runnertest.Wrap(link, runnertest.Plan{Kind: kind, OnWrite: true, After: after}, runnertest.NewRand(1))
	}

	if handshake {
		if err := greet(link, role); err != nil {
			return err
		}
	}

	var sess *smux.Session
	if role == "client" {
		sess, err = proto.NewClientSession(link)
	} else {
		sess, err = proto.NewServerSession(link)
	}
	if err != nil {
		return err
	}
	defer sess.Close()

	var control *smux.Stream
	if role == "client" {
		control, err = proto.OpenControl(sess)
	} else {
		control, err = proto.AcceptControl(sess)
	}
	if err != nil {
		return err
	}
	go accept(sess)
	return serveControl(sess, control)
}

// greet runs this side of the handshake.
func greet(link io.ReadWriteCloser, role string) error {
	ctx := context.Background()
	if role == "client" {
		_, err := proto.ClientHandshake(ctx, link, proto.Hello{Proto: proto.CurrentProto, MinProto: 1, KiraVersion: "muxpeer"})
		return err
	}
	_, err := proto.ServerHandshake(ctx, link, proto.ServerInfo{Proto: proto.CurrentProto, RunnerVersion: "muxpeer"})
	return err
}

// accept serves the streams the other side opens. Each starts with one line that says what to do.
func accept(sess *smux.Session) {
	for {
		s, err := sess.AcceptStream()
		if err != nil {
			return
		}
		go serve(sess, s)
	}
}

func serve(sess *smux.Session, s *smux.Stream) {
	br := bufio.NewReader(s)
	line, err := br.ReadString('\n')
	if err != nil {
		return
	}
	f := strings.Fields(line)
	switch f[0] {
	case "echo":
		_, _ = io.Copy(s, br)
		_ = s.CloseWrite()
	case "sink":
		h := sha256.New()
		n, _ := io.Copy(h, br)
		fmt.Fprintf(s, "%d %s\n", n, hex.EncodeToString(h.Sum(nil)))
		_ = s.CloseWrite()
	case "source":
		size, _ := strconv.Atoi(f[1])
		sum, err := send(s, size)
		if err == nil {
			_ = s.CloseWrite()
		}
		// The checksum goes on the control stream, so it cannot arrive before the data.
		sources.Store(s.ID(), sum)
	case "stall":
		<-sess.CloseChan()
	}
}

var sources sync.Map

// block is the repeated payload; a counter in front of each copy makes every copy differ.
var block = func() []byte {
	b := make([]byte, 64<<10)
	x := uint32(2463534242)
	for i := range b {
		x ^= x << 13
		x ^= x >> 17
		x ^= x << 5
		b[i] = byte(x)
	}
	return b
}()

func send(w io.Writer, size int) (string, error) {
	h := sha256.New()
	buf := append([]byte(nil), block...)
	for i := 0; size > 0; i++ {
		binary.LittleEndian.PutUint64(buf, uint64(i))
		n := min(size, len(buf))
		h.Write(buf[:n])
		if _, err := w.Write(buf[:n]); err != nil {
			return "", err
		}
		size -= n
	}
	return hex.EncodeToString(h.Sum(nil)), nil
}

// peer holds what the command handlers share.
type peer struct {
	sess    *smux.Session
	mu      sync.Mutex
	control *smux.Stream
}

func (p *peer) reply(format string, a ...any) {
	p.mu.Lock()
	defer p.mu.Unlock()
	fmt.Fprintf(p.control, format+"\n", a...)
}

// handlers maps a command line to what it does; args are the fields after the name.
var handlers = map[string]func(p *peer, args []int){
	"ping": func(p *peer, _ []int) { p.reply("pong") },
	// open <streams> <bytes>: each is echoed by the other side and compared.
	"open": func(p *peer, a []int) { go func() { p.reply("open %d", openEcho(p.sess, a[0], a[1])) }() },
	// flood <streams> <bytes>
	"flood": func(p *peer, a []int) {
		p.reply("ok")
		for range a[0] {
			go push(p.sess, func(s *smux.Stream) error { _, err := send(s, a[1]); return err })
		}
	},
	"frames": func(p *peer, _ []int) {
		p.reply("ok")
		go push(p.sess, smallFrames)
	},
	"ask": func(p *peer, _ []int) { go p.ask() },
	// sum <stream id>: checksum of what a source stream sent.
	"sum": func(p *peer, a []int) { go p.sum(uint32(a[0])) },
}

func serveControl(sess *smux.Session, control *smux.Stream) error {
	p := &peer{sess: sess, control: control}
	br := bufio.NewReader(control)
	for {
		line, err := br.ReadString('\n')
		if err != nil {
			return nil
		}
		f := strings.Fields(line)
		if f[0] == "quit" {
			return nil
		}
		args := make([]int, len(f)-1)
		for i := range args {
			args[i], _ = strconv.Atoi(f[i+1])
		}
		if handle, ok := handlers[f[0]]; ok {
			handle(p, args)
		}
	}
}

// smallFrames writes 10,000 one-byte frames, then 256 KiB in 32 KiB frames.
func smallFrames(s *smux.Stream) error {
	for i := range 10_000 {
		if _, err := s.Write([]byte{byte(i)}); err != nil {
			return err
		}
	}
	for range 8 {
		if _, err := s.Write(block[:32<<10]); err != nil {
			return err
		}
	}
	return nil
}

// ask opens a stream, closes its write side and reports what comes back.
func (p *peer) ask() {
	s, err := p.sess.OpenStream()
	if err != nil {
		p.reply("ask failed %v", err)
		return
	}
	defer s.Close()
	_, _ = s.Write([]byte("question"))
	_ = s.CloseWrite()
	h := sha256.New()
	_ = s.SetReadDeadline(time.Now().Add(20 * time.Second))
	n, err := io.Copy(h, s)
	if err != nil {
		p.reply("ask failed after %d bytes: %v", n, err)
		return
	}
	p.reply("ask %d %s", n, hex.EncodeToString(h.Sum(nil)))
}

func (p *peer) sum(id uint32) {
	for range 2000 {
		if v, ok := sources.Load(id); ok {
			p.reply("sum %s", v)
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	p.reply("sum missing")
}

// push opens a stream, writes to it and half-closes it.
func push(sess *smux.Session, write func(*smux.Stream) error) {
	s, err := sess.OpenStream()
	if err != nil {
		return
	}
	if write(s) == nil {
		_ = s.CloseWrite()
	}
}

func openEcho(sess *smux.Session, streams, size int) int {
	var wg sync.WaitGroup
	var mu sync.Mutex
	ok := 0
	for i := range streams {
		wg.Go(func() {
			s, err := sess.OpenStream()
			if err != nil {
				return
			}
			defer s.Close()
			_ = s.SetDeadline(time.Now().Add(60 * time.Second))
			want := make([]byte, size)
			for j := range want {
				want[j] = byte(i + j)
			}
			if _, err := s.Write(want); err != nil {
				return
			}
			_ = s.CloseWrite()
			got, err := io.ReadAll(s)
			if err == nil && bytes.Equal(got, want) {
				mu.Lock()
				ok++
				mu.Unlock()
			}
		})
	}
	wg.Wait()
	return ok
}
