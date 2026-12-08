package runnertest

import (
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"os"
	"os/signal"
	"strconv"
	"sync"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/stopcli"
)

// Environment a process daemon reads, so a scenario can shrink its journal.
const (
	EnvRetain  = "KIRA_RUNNERTEST_RETAIN"  // output bytes kept per session
	EnvSegment = "KIRA_RUNNERTEST_SEGMENT" // journal segment size
)

// HelperClientArg makes the test binary run as a desktop client, so a scenario can kill -9 it.
const HelperClientArg = "helper-client"

// Main is a package's TestMain. The test binary stands in for kira-runner (`daemon --state dir`),
// a killable desktop client (`helper-client`) and `kira-runner list|stop`; anything else runs
// the tests.
func Main(m *testing.M) {
	if len(os.Args) > 1 {
		switch os.Args[1] {
		case "daemon":
			os.Exit(runDaemon(os.Args[2:]))
		case HelperClientArg:
			os.Exit(runHelperClient(os.Args[2:]))
		case "pack-bridge":
			os.Exit(runPackBridge(os.Args[2:]))
		case KiraGitArg:
			os.Exit(runKiraGit(os.Args[2:]))
		case PackClientArg:
			os.Exit(runPackClient(os.Args[2:]))
		case "list", "stop":
			os.Exit(stopcli.Run(os.Args[1], os.Args[2:], os.Stdout, os.Stderr))
		}
	}
	os.Exit(m.Run())
}

func envInt(name string) int64 {
	n, _ := strconv.ParseInt(os.Getenv(name), 10, 64)
	return n
}

func runDaemon(args []string) int {
	fs := flag.NewFlagSet("daemon", flag.ExitOnError)
	state := fs.String("state", "", "")
	_ = fs.Parse(args)
	cfg := daemon.ServerConfig{State: *state, Version: "chaos", UserEnv: loginshell.NewUserEnv(loginshell.UserEnvOptions{})}
	cfg.Sessions.Journal.OutputRetain = envInt(EnvRetain)
	cfg.Sessions.Journal.SegmentSize = envInt(EnvSegment)
	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGTERM)
	defer stop()
	if err := daemon.Run(ctx, cfg); err != nil && !errors.Is(err, daemon.ErrAlreadyRunning) {
		return 1
	}
	return 0
}

// fileStore is a SeqStore in a JSON file, written through before SetLastSeq returns, so a kill -9
// never loses a persisted seq.
type fileStore struct {
	mu   sync.Mutex
	path string
}

func (f *fileStore) read() map[string]uint64 {
	m := map[string]uint64{}
	if b, err := os.ReadFile(f.path); err == nil {
		_ = json.Unmarshal(b, &m)
	}
	return m
}

func (f *fileStore) LastSeq(id string) (uint64, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.read()[id], nil
}

func (f *fileStore) SetLastSeq(id string, seq uint64) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	m := f.read()
	m[id] = max(m[id], seq)
	b, _ := json.Marshal(m)
	tmp := f.path + ".tmp"
	if err := os.WriteFile(tmp, b, 0o600); err != nil {
		return err
	}
	return os.Rename(tmp, f.path)
}

// HelperClientEnv names the files of a helper client, for the test that starts it.
type HelperClientEnv struct{ State, Store, Applied, Session string }

// Args is the command line that runs the helper client.
func (h HelperClientEnv) Args() []string {
	return []string{HelperClientArg, "--state", h.State, "--store", h.Store, "--applied", h.Applied, "--session", h.Session}
}

// runHelperClient attaches one session from its stored seq and appends one line per applied seq
// to the applied file, then exits 0 once the session ended.
func runHelperClient(args []string) int {
	fs := flag.NewFlagSet(HelperClientArg, flag.ExitOnError)
	state := fs.String("state", "", "")
	store := fs.String("store", "", "")
	applied := fs.String("applied", "", "")
	session := fs.String("session", "", "")
	_ = fs.Parse(args)
	out, err := os.OpenFile(*applied, os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0o600)
	if err != nil {
		return 2
	}
	defer out.Close()
	c := client.New(client.Config{
		Transport: Unix(*state), Store: &fileStore{path: *store}, Options: client.Options{KiraVersion: "helper"},
	})
	defer c.Close()
	s, err := c.Open(*session, client.HandlerFunc(func(r *proto.Record) error {
		_, err := fmt.Fprintf(out, "%d\n", r.Seq)
		return err
	}))
	if err != nil {
		return 3
	}
	select {
	case <-s.Done():
	case <-time.After(60 * time.Second):
		return 4
	}
	if s.Err() != nil {
		return 5
	}
	return 0
}
