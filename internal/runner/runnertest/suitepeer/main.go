// Command suitepeer is the runner daemon of the Rust suite's tests that set a knob or read Debug.
// It takes the released command line, `suitepeer daemon --state <dir> [--idle <duration>]`, reads
// its options from <dir>/suite.json, and with "control" set obeys one command per line on stdin:
//
//	chaos <tear> <sync>   writes and fsyncs fail with these probabilities
//	fill <bytes>          the disk fills after this many more bytes
//	heal                  the disk has space again
//	jump <ms>             the daemon's clock moves, either way
//	counts                disk faults so far and hooks received
//
// Each command answers one JSON line on stdout. The end of stdin closes the daemon.
package main

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"log/slog"
	"os"
	"os/signal"
	"path/filepath"
	"strconv"
	"strings"
	"sync/atomic"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/runnertest"
)

// options is <state>/suite.json. A zero field keeps the daemon's default.
type options struct {
	Version        string `json:"version"` // default "chaos"
	IdleMs         int64  `json:"idleMs"`
	DrainGraceMs   int64  `json:"drainGraceMs"`
	OpTimeoutMs    int64  `json:"opTimeoutMs"`
	Segment        int64  `json:"segment"`
	Retain         int64  `json:"retain"`
	RetryInitialMs int64  `json:"retryInitialMs"`
	RetryMaxMs     int64  `json:"retryMaxMs"`
	Env            string `json:"env"` // "base" (default) or "probe", the login shell's
	Disk           *disk  `json:"disk"`
	Debug          bool   `json:"debug"`
	Control        bool   `json:"control"`
}

type disk struct {
	Seed uint64  `json:"seed"`
	Tear float64 `json:"tear"`
	Sync float64 `json:"sync"`
}

// peer is what the control commands act on.
type peer struct {
	fs     *runnertest.FS
	offset atomic.Int64 // added to the clock, in nanoseconds
	hooks  atomic.Int64
}

func (p *peer) now() time.Time { return time.Now().Add(time.Duration(p.offset.Load())) }

// hookCounter counts the daemon's "hook received" records and passes the rest of the log on.
type hookCounter struct {
	slog.Handler
	n *atomic.Int64
}

func (h hookCounter) Enabled(context.Context, slog.Level) bool { return true }

func (h hookCounter) Handle(ctx context.Context, r slog.Record) error {
	if r.Message == "hook received" {
		h.n.Add(1)
	}
	if !h.Handler.Enabled(ctx, r.Level) {
		return nil
	}
	return h.Handler.Handle(ctx, r)
}

func (h hookCounter) WithAttrs(a []slog.Attr) slog.Handler {
	return hookCounter{h.Handler.WithAttrs(a), h.n}
}

func (h hookCounter) WithGroup(name string) slog.Handler {
	return hookCounter{h.Handler.WithGroup(name), h.n}
}

func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, "suitepeer:", err)
		os.Exit(1)
	}
}

func run(args []string) error {
	if len(args) == 0 || args[0] != "daemon" {
		return errors.New("usage: suitepeer daemon --state <dir> [--idle <duration>]")
	}
	flags := flag.NewFlagSet("daemon", flag.ContinueOnError)
	state := flags.String("state", "", "state dir")
	idle := flags.Duration("idle", daemon.DefaultIdleTimeout, "exit after this long with no session and no client")
	if err := flags.Parse(args[1:]); err != nil {
		return err
	}
	if *state == "" {
		return errors.New("--state is required")
	}
	o, err := readOptions(*state)
	if err != nil {
		return err
	}
	p := &peer{}
	cfg, logFile, err := p.config(*state, *idle, o)
	if err != nil {
		return err
	}
	if logFile != nil {
		defer logFile.Close()
	}
	return p.serve(cfg, o.Control)
}

func readOptions(state string) (options, error) {
	var o options
	b, err := os.ReadFile(filepath.Join(state, "suite.json"))
	if errors.Is(err, os.ErrNotExist) {
		return o, nil
	}
	if err != nil {
		return o, err
	}
	d := json.NewDecoder(bytes.NewReader(b))
	d.DisallowUnknownFields()
	if err := d.Decode(&o); err != nil {
		return o, fmt.Errorf("suite.json: %w", err)
	}
	return o, nil
}

func ms(n int64) time.Duration { return time.Duration(n) * time.Millisecond }

// config is the daemon's config, and the log file to close after it when suitepeer opened one.
func (p *peer) config(state string, idle time.Duration, o options) (daemon.ServerConfig, io.Closer, error) {
	cfg := daemon.ServerConfig{State: state, Version: o.Version, IdleTimeout: idle, OpTimeout: ms(o.OpTimeoutMs)}
	if cfg.Version == "" {
		cfg.Version = "chaos"
	}
	if o.IdleMs != 0 {
		cfg.IdleTimeout = ms(o.IdleMs)
	}
	switch o.Env {
	case "", "base":
		cfg.UserEnv = loginshell.NewUserEnv(loginshell.UserEnvOptions{})
	case "probe":
		cfg.UserEnv = loginshell.NewUserEnv(loginshell.UserEnvOptions{Probe: true})
	default:
		return cfg, nil, fmt.Errorf("suite.json: env %q", o.Env)
	}
	cfg.Sessions.DrainGrace = ms(o.DrainGraceMs)
	j := &cfg.Sessions.Journal
	j.SegmentSize, j.OutputRetain = o.Segment, o.Retain
	j.RetryInitial, j.RetryMax = ms(o.RetryInitialMs), ms(o.RetryMaxMs)
	if o.Disk != nil || o.Control {
		d := disk{}
		if o.Disk != nil {
			d = *o.Disk
		}
		p.fs = runnertest.NewFS(journal.OS, runnertest.NewRand(d.Seed))
		p.fs.Chaos(d.Tear, d.Sync)
		j.FS = p.fs
	}
	if o.Debug {
		if err := os.Setenv(daemon.DebugEnv, "1"); err != nil {
			return cfg, nil, err
		}
	}
	if !o.Control {
		return cfg, nil, nil
	}
	cfg.Now, cfg.Sessions.Now = p.now, p.now
	if err := os.MkdirAll(state, 0o700); err != nil {
		return cfg, nil, err
	}
	f, err := os.OpenFile(filepath.Join(state, daemon.LogFile), os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0o600)
	if err != nil {
		return cfg, nil, err
	}
	cfg.Log = slog.New(hookCounter{slog.NewTextHandler(f, &slog.HandlerOptions{Level: slog.LevelDebug}), &p.hooks})
	return cfg, f, nil
}

// serve runs the daemon until a signal, its idle timeout or, under control, the end of stdin.
func (p *peer) serve(cfg daemon.ServerConfig, control bool) error {
	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()
	s, err := daemon.Start(cfg)
	if errors.Is(err, daemon.ErrAlreadyRunning) {
		return nil
	}
	if err != nil {
		return err
	}
	var eof chan error // stays nil, so never ready, without control
	if control {
		eof = make(chan error, 1)
		go func() { eof <- p.obey(os.Stdin, os.Stdout) }()
	}
	select {
	case <-ctx.Done():
	case <-s.Done():
	case err = <-eof:
	}
	return errors.Join(err, s.Close())
}

func (p *peer) obey(in io.Reader, out io.Writer) error {
	lines := bufio.NewScanner(in)
	answers := json.NewEncoder(out)
	for lines.Scan() {
		answer, err := p.control(strings.Fields(lines.Text()))
		if err != nil {
			answer = map[string]any{"error": err.Error()}
		}
		if err := answers.Encode(answer); err != nil {
			return err
		}
	}
	return lines.Err()
}

func (p *peer) control(f []string) (map[string]any, error) {
	done := map[string]any{"ok": true}
	arity := map[string]int{"chaos": 2, "fill": 1, "heal": 0, "jump": 1, "counts": 0}
	if len(f) == 0 {
		return nil, errors.New("empty command")
	}
	if n, ok := arity[f[0]]; !ok || len(f) != n+1 {
		return nil, fmt.Errorf("bad command %q", strings.Join(f, " "))
	}
	switch f[0] {
	case "chaos":
		tear, terr := strconv.ParseFloat(f[1], 64)
		sync, serr := strconv.ParseFloat(f[2], 64)
		if err := errors.Join(terr, serr); err != nil {
			return nil, err
		}
		p.fs.Chaos(tear, sync)
	case "fill":
		n, err := strconv.ParseInt(f[1], 10, 64)
		if err != nil {
			return nil, err
		}
		p.fs.FillAfter(n)
	case "heal":
		p.fs.Heal()
	case "jump":
		n, err := strconv.ParseInt(f[1], 10, 64)
		if err != nil {
			return nil, err
		}
		p.offset.Add(int64(ms(n)))
	case "counts":
		torn, full, syncFail := p.fs.Counts()
		return map[string]any{"torn": torn, "full": full, "syncFail": syncFail, "hooks": p.hooks.Load()}, nil
	}
	return done, nil
}
