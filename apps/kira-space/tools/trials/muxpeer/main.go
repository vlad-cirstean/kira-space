// Command muxpeer is the Go end of the multiplexer trial: a smux session with the runner's own
// configuration, driven by line commands on the control stream.
package main

import (
	"bufio"
	"bytes"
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
	listen := flag.Bool("listen", false, "listen on the socket instead of dialing it")
	bench := flag.Int("bench", 0, "client only: move this many MiB each way and print the seconds")
	fault := flag.String("fault", "", "fault on bytes this side writes: cut, truncate or flip")
	after := flag.Int("after", 0, "bytes written before the fault fires")
	flag.Parse()
	if err := run(*sock, *role, *listen, *bench, *fault, *after); err != nil {
		fmt.Fprintln(os.Stderr, "muxpeer:", err)
		os.Exit(1)
	}
}

func dial(sock string, listen bool) (net.Conn, error) {
	if !listen {
		return net.Dial("unix", sock)
	}
	l, err := net.Listen("unix", sock)
	if err != nil {
		return nil, err
	}
	defer l.Close()
	fmt.Println("listening")
	return l.Accept()
}

func run(sock, role string, listen bool, bench int, fault string, after int) error {
	conn, err := dial(sock, listen)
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

	if bench > 0 {
		return benchmark(sess, bench)
	}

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
	return commands(sess, control)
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

func commands(sess *smux.Session, control *smux.Stream) error {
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

func benchmark(sess *smux.Session, mib int) error {
	size := mib << 20
	// The server takes the first stream as its control stream. An unreferenced stream is closed
	// by the garbage collector, which would end the server.
	control, err := proto.OpenControl(sess)
	if err != nil {
		return err
	}
	defer control.Close()
	up, err := sess.OpenStream()
	if err != nil {
		return err
	}
	start := time.Now()
	fmt.Fprintf(up, "sink\n")
	if _, err := send(up, size); err != nil {
		return err
	}
	_ = up.CloseWrite()
	if _, err := io.ReadAll(up); err != nil {
		return err
	}
	upTook := time.Since(start)

	down, err := sess.OpenStream()
	if err != nil {
		return err
	}
	start = time.Now()
	fmt.Fprintf(down, "source %d\n", size)
	if n, err := io.Copy(io.Discard, down); err != nil || n != int64(size) {
		return fmt.Errorf("download: %d bytes: %v", n, err)
	}
	fmt.Printf("%.3f %.3f\n", upTook.Seconds(), time.Since(start).Seconds())
	return nil
}
