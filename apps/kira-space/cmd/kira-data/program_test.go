package main

import (
	"bytes"
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"log/slog"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/doorwire"
	"github.com/kirathecat/kira-studio/internal/filelock"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sidecar/client"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
	"github.com/kirathecat/kira-studio/internal/wireschema"
)

// The test binary is also the program, over a fake block, when these are set.
const (
	modeEnv = "KIRA_DATA_TEST_BLOCK"
	// realBlockMode runs the program as shipped, over the real block.
	realBlockMode = "real"
	// markEnv names a file that takes one line per Close of the fake block.
	markEnv = "KIRA_DATA_TEST_MARK"
)

func TestMain(m *testing.M) {
	if mode := os.Getenv(modeEnv); mode != "" {
		if mode == realBlockMode {
			os.Exit(run(buildBlock, storageKey))
		}
		os.Exit(run(fakeBlock(mode), fakeKey(mode)))
	}
	os.Exit(m.Run())
}

// Probe is the fake block's one bound service.
type Probe struct{ cipher *secrets.Cipher }

// Seal encrypts as saving a secret does.
func (p Probe) Seal(plain string) (string, error) {
	return p.cipher.Encrypt(secrets.ScopeConnection, plain)
}

func (p Probe) Status() secrets.Status { return p.cipher.Status() }

// fakeBlock asks the core for the settings during assembly, as the block does.
func fakeBlock(mode string) newBlockFunc {
	return func(ctx context.Context, o blockOptions) (*block, error) {
		if _, err := o.Core.Settings.Get(ctx, door.Empty{}); err != nil {
			return nil, err
		}
		slog.Info("block options", "options", fmt.Sprintf("%+v", o))
		switch mode {
		case "fail":
			return nil, ipcerr.New("E_NOT_FOUND", "the block did not start")
		case "panic":
			panic(fmt.Sprintf("options %+v", o))
		}
		return &block{
			Doors:    doorwire.Block{},
			Services: []any{Probe{o.Cipher}},
			Close: func() {
				f, err := os.OpenFile(os.Getenv(markEnv), os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o600)
				if err == nil {
					_, _ = f.WriteString("closed\n")
					_ = f.Close()
				}
			},
		}, nil
	}
}

type running struct {
	t      *testing.T
	cmd    *exec.Cmd
	conn   *client.Conn
	stderr *bytes.Buffer
	mark   string
	exited chan error
	once   sync.Once
	err    error

	mu sync.Mutex
	// hosts are the calls the program made.
	hosts []string
	// hold, while open, keeps the settings read of Start unanswered.
	hold chan struct{}
}

// start runs the program in mode with a core that answers every door with an empty value.
func start(t *testing.T, mode string, hold bool) *running {
	t.Helper()
	return startProgram(t, os.Args[0], mode, hold)
}

// startProgram runs the program file as start runs the test binary.
func startProgram(t *testing.T, program, mode string, hold bool) *running {
	t.Helper()
	r := &running{t: t, stderr: &bytes.Buffer{}, mark: filepath.Join(t.TempDir(), "mark"), exited: make(chan error, 1), hold: make(chan struct{})}
	if !hold {
		close(r.hold)
	}
	r.cmd = exec.Command(program)
	r.cmd.Env = append(os.Environ(), modeEnv+"="+mode, markEnv+"="+r.mark)
	r.cmd.Stderr = r.stderr
	in, err := r.cmd.StdinPipe()
	if err != nil {
		t.Fatal(err)
	}
	out, err := r.cmd.StdoutPipe()
	if err != nil {
		t.Fatal(err)
	}
	if err := r.cmd.Start(); err != nil {
		t.Fatal(err)
	}
	r.conn, err = client.Dial(out, in, client.Options{Schema: wireschema.Hash, Host: func(ctx context.Context, method string, _ json.RawMessage) (any, error) {
		r.mu.Lock()
		r.hosts = append(r.hosts, method)
		r.mu.Unlock()
		if method == "DoorSettings.Get" {
			select {
			case <-r.hold:
			case <-ctx.Done():
			}
		}
		return struct{}{}, nil
	}})
	if err != nil {
		t.Fatal(err)
	}
	go func() { r.exited <- r.cmd.Wait() }()
	t.Cleanup(func() {
		_ = r.cmd.Process.Kill()
		r.wait()
	})
	return r
}

// wait is the program's end, within the stop limit.
func (r *running) wait() error {
	r.t.Helper()
	r.once.Do(func() {
		select {
		case r.err = <-r.exited:
		case <-time.After(stopBound + time.Second):
			r.t.Errorf("the program did not end in %v", stopBound+time.Second)
			_ = r.cmd.Process.Kill()
			r.err = <-r.exited
		}
	})
	return r.err
}

func (r *running) called(method string) bool {
	r.mu.Lock()
	defer r.mu.Unlock()
	return slices.Contains(r.hosts, method)
}

func (r *running) waitCalled(method string) {
	r.t.Helper()
	deadline := time.Now().Add(5 * time.Second)
	for !r.called(method) {
		if time.Now().After(deadline) {
			r.t.Fatalf("the program never called %s:\n%s", method, r.stderr)
		}
		time.Sleep(time.Millisecond)
	}
}

func (r *running) call(method string, result any, args ...any) error {
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	return r.conn.Call(ctx, method, args, result)
}

func (r *running) startHome(args door.LifeStart) error {
	return r.call("DoorLife.Start", nil, args)
}

func (r *running) closes() int {
	data, err := os.ReadFile(r.mark)
	if err != nil {
		return 0
	}
	return strings.Count(string(data), "closed")
}

var testKey = bytes.Repeat([]byte("k9Q!"), 8)

func keyed(home string) door.LifeStart {
	return door.LifeStart{
		Home:  home,
		Key:   door.Secret(base64.StdEncoding.EncodeToString(testKey)),
		Store: door.StoreStatus{Available: true, Backend: secrets.BackendKeychain},
	}
}

func code(err error) string {
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return ie.Code
	}
	return fmt.Sprint(err)
}

func TestCallBeforeStartWaits(t *testing.T) {
	r := start(t, "ok", true)
	early := make(chan error, 1)
	var status secrets.Status
	go func() { early <- r.call("Probe.Status", &status) }()
	started := make(chan error, 1)
	home := t.TempDir()
	go func() { started <- r.startHome(keyed(home)) }()
	r.waitCalled("DoorSettings.Get")
	if got := code(r.startHome(keyed(home))); got != string(ipcerr.CodeContract) {
		t.Errorf("a Start during Start: %s", got)
	}
	select {
	case err := <-early:
		t.Fatalf("a call was answered before Start finished: %v", err)
	case <-time.After(200 * time.Millisecond):
	}
	close(r.hold)
	if err := <-started; err != nil {
		t.Fatalf("Start: %v\n%s", err, r.stderr)
	}
	if err := <-early; err != nil || !status.Available {
		t.Errorf("the held call: %+v, %v", status, err)
	}
	if got := code(r.startHome(keyed(home))); got != string(ipcerr.CodeContract) {
		t.Errorf("a second Start: %s", got)
	}
}

func TestFailedStartAnswersEveryCallAndQuits(t *testing.T) {
	r := start(t, "fail", true)
	early := make(chan error, 1)
	go func() { early <- r.call("Probe.Status", nil) }()
	home := t.TempDir()
	started := make(chan error, 1)
	go func() { started <- r.startHome(keyed(home)) }()
	r.waitCalled("DoorSettings.Get")
	close(r.hold)
	for what, err := range map[string]error{
		"Start": <-started, "the held call": <-early, "a later call": r.call("Probe.Status", nil),
		"a second Start": r.startHome(keyed(home)), "Stop": r.call("DoorLife.Stop", nil, door.Empty{}),
	} {
		if code(err) != "E_NOT_FOUND" {
			t.Errorf("%s: %v", what, err)
		}
	}
	select {
	case <-r.exited:
		t.Fatal("the program ended by itself")
	case <-time.After(100 * time.Millisecond):
	}
	if err := r.conn.Quit(); err != nil {
		t.Fatal(err)
	}
	if err := r.wait(); err != nil || !r.called(hostcall.AppExit) {
		t.Errorf("quit: %v, told the core %t", err, r.called(hostcall.AppExit))
	}
}

func TestKeyOfAWrongLengthIsRefused(t *testing.T) {
	r := start(t, "ok", false)
	args := keyed(t.TempDir())
	short := base64.StdEncoding.EncodeToString(testKey[:16])
	args.Key = door.Secret(short)
	err := r.startHome(args)
	if code(err) != string(ipcerr.CodeContract) || strings.Contains(err.Error(), short) || strings.Contains(err.Error(), string(testKey[:16])) {
		t.Errorf("a 16 byte key: %v", err)
	}
}

func TestWithoutAKeySavingASecretFails(t *testing.T) {
	r := start(t, "ok", false)
	if err := r.startHome(door.LifeStart{Home: t.TempDir(), Store: door.StoreStatus{Backend: secrets.BackendUnavailable}}); err != nil {
		t.Fatalf("Start: %v\n%s", err, r.stderr)
	}
	var status secrets.Status
	if err := r.call("Probe.Status", &status); err != nil || status.Available || status.Reason == nil {
		t.Errorf("status %+v, %v", status, err)
	}
	if got := code(r.call("Probe.Seal", nil, "s3cr3t")); got != string(ipcerr.CodeSecretStore) {
		t.Errorf("saving a secret: %s", got)
	}
}

// The key and its base64 reach no log, stderr line, file or error, also when Start panics.
func TestKeyIsNeverWritten(t *testing.T) {
	for _, mode := range []string{"ok", "fail", "panic"} {
		t.Run(mode, func(t *testing.T) {
			r := start(t, mode, false)
			home := t.TempDir()
			said := fmt.Sprint(r.startHome(keyed(home)))
			if mode == "ok" {
				var sealed string
				if err := r.call("Probe.Seal", &sealed, "s3cr3t"); err != nil || !strings.HasPrefix(sealed, "kira:v3:") {
					t.Fatalf("seal: %q, %v", sealed, err)
				}
			}
			if err := r.conn.Quit(); err != nil {
				t.Fatal(err)
			}
			if err := r.wait(); err != nil {
				t.Fatalf("quit: %v\n%s", err, r.stderr)
			}
			text := said + r.stderr.String()
			err := filepath.WalkDir(home, func(path string, d fs.DirEntry, err error) error {
				if err != nil || d.IsDir() {
					return err
				}
				data, err := os.ReadFile(path)
				text += string(data)
				return err
			})
			if err != nil {
				t.Fatal(err)
			}
			for _, secret := range []string{string(testKey), base64.StdEncoding.EncodeToString(testKey)} {
				if strings.Contains(text, secret) {
					t.Errorf("the key was written:\n%s", text)
				}
			}
			if !strings.Contains(text, "block options") {
				t.Errorf("no block log line, so the check saw no log:\n%s", text)
			}
		})
	}
}

// The program opens its own files only, and one program at a time holds them.
func TestHomeAndLock(t *testing.T) {
	home := t.TempDir()
	first := start(t, "ok", false)
	if err := first.startHome(keyed(home)); err != nil {
		t.Fatalf("Start: %v\n%s", err, first.stderr)
	}
	second := start(t, "ok", false)
	if err := second.startHome(keyed(home)); err == nil || !strings.Contains(err.Error(), "another program") {
		t.Errorf("a second program: %v", err)
	}
	if err := first.cmd.Process.Signal(syscall.SIGKILL); err != nil {
		t.Fatal(err)
	}
	first.wait()
	third := start(t, "ok", false)
	if err := third.startHome(keyed(home)); err != nil {
		t.Fatalf("after a kill: %v\n%s", err, third.stderr)
	}

	var files []string
	err := filepath.WalkDir(home, func(path string, d fs.DirEntry, err error) error {
		if err == nil && !d.IsDir() {
			rel, _ := filepath.Rel(home, path)
			rel = strings.TrimSuffix(strings.TrimSuffix(rel, "-wal"), "-shm")
			if strings.HasPrefix(rel, "logs/data-") {
				rel = "logs/data-<date>.log"
			}
			files = append(files, rel)
		}
		return err
	})
	if err != nil {
		t.Fatal(err)
	}
	slices.Sort(files)
	if want := []string{"data.db", "data.lock", "logs/data-<date>.log"}; !slices.Equal(slices.Compact(files), want) {
		t.Errorf("files %v, want %v", files, want)
	}
}

func TestStop(t *testing.T) {
	t.Run("pipe closed during Start", func(t *testing.T) {
		r := start(t, "ok", true)
		go func() { _ = r.startHome(keyed(t.TempDir())) }()
		r.waitCalled("DoorSettings.Get")
		_ = r.conn.Close()
		if err := r.wait(); err != nil {
			t.Errorf("exit: %v\n%s", err, r.stderr)
		}
	})
	t.Run("quit during Start", func(t *testing.T) {
		r := start(t, "ok", true)
		go func() { _ = r.startHome(keyed(t.TempDir())) }()
		r.waitCalled("DoorSettings.Get")
		if err := r.conn.Quit(); err != nil {
			t.Fatal(err)
		}
		if err := r.wait(); err != nil || !r.called(hostcall.AppExit) {
			t.Errorf("exit: %v, told the core %t\n%s", err, r.called(hostcall.AppExit), r.stderr)
		}
	})
	for name, stop := range map[string]func(*running){
		"pipe closed": func(r *running) { _ = r.conn.Close() },
		"quit":        func(r *running) { _ = r.conn.Quit() },
		"signal":      func(r *running) { _ = r.cmd.Process.Signal(syscall.SIGTERM) },
		"Life.Stop, then quit": func(r *running) {
			if err := r.call("DoorLife.Stop", nil, door.Empty{}); err != nil {
				t.Errorf("Stop: %v", err)
			}
			_ = r.conn.Quit()
		},
	} {
		t.Run(name, func(t *testing.T) {
			r := start(t, "ok", false)
			if err := r.startHome(keyed(t.TempDir())); err != nil {
				t.Fatalf("Start: %v\n%s", err, r.stderr)
			}
			stop(r)
			if err := r.wait(); err != nil || r.closes() != 1 {
				t.Errorf("exit: %v, block closed %d times\n%s", err, r.closes(), r.stderr)
			}
		})
	}
}

// fakeKey answers the test's key, or does what the mode asks of a key read.
func fakeKey(mode string) keyReader {
	return func(create bool) ([]byte, secrets.KeyState, error) {
		// A state comes with the key, which must then stay here.
		if state, ok := strings.CutPrefix(mode, "state:"); ok {
			return bytes.Clone(testKey), secrets.KeyState(state), errors.New("the keychain said no")
		}
		switch mode {
		case "key-hang":
			fmt.Fprintln(os.Stderr, "reading the key")
			select {}
		case "key-panic":
			panic(fmt.Sprintf("key %s %s", testKey, base64.StdEncoding.EncodeToString(testKey)))
		case "key-if-made":
			if !create {
				return nil, secrets.KeyMissing, nil
			}
		}
		return bytes.Clone(testKey), secrets.KeyOK, nil
	}
}

// A block that does not close must not keep the home's lock from the next program.
func TestStopFreesTheLockOfAStuckBlock(t *testing.T) {
	path := filepath.Join(t.TempDir(), lockFile)
	lock, ok, err := filelock.TryLock(path)
	if err != nil || !ok {
		t.Fatalf("lock: %v %v", ok, err)
	}
	stuck := make(chan struct{})
	defer close(stuck)
	p := newProgram(nil, nil, nil)
	p.stopBound = 10 * time.Millisecond
	p.lock = lock
	p.block = &block{Close: func() { <-stuck }}

	p.stop()
	next, ok, err := filelock.TryLock(path)
	if err != nil || !ok {
		t.Fatalf("lock after stop: %v %v", ok, err)
	}
	_ = next.Close()
}
