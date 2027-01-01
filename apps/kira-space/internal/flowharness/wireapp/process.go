package wireapp

import (
	"bytes"
	"errors"
	"fmt"
	"io/fs"
	"maps"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/internal/sidecar/client"
)

const (
	// EnvBackend picks the backend under test: unset or "go" builds kira-backend, "split"
	// builds it with the block in kira-data, "rust" builds kira-headless, "reference" builds
	// kira-backend from rig.EnvReferenceDir, "empty" is rig's backend that does nothing, an
	// absolute path is that program.
	EnvBackend = "KIRA_TEST_BACKEND"
	// EnvOptions tells a test build of the backend where its options document is.
	EnvOptions = "KIRA_TEST_OPTIONS"

	backendGo        = "go"
	backendEmpty     = "empty"
	backendRust      = "rust"
	backendReference = "reference"
	backendSplit     = "split"

	// envDataProgram tells the split backend where kira-data is.
	envDataProgram = "KIRA_TEST_DATA_PROGRAM"

	restartedFlag = "--restarted"

	helloTimeout = time.Minute
	exitTimeout  = time.Minute
)

var goBackend = &rig.Program{
	Name: "kira-backend", Package: "github.com/kirathecat/kira-studio/apps/kira-space/cmd/kira-backend",
	Tags: "kiratest",
}

var referenceBackend = &rig.Program{
	Name: goBackend.Name, Package: goBackend.Package, Tags: goBackend.Tags, Reference: true,
}

var dataProgram = &rig.Program{
	Name: "kira-data", Package: "github.com/kirathecat/kira-studio/apps/kira-space/cmd/kira-data",
	Tags: "kiratest",
}

var rustBackend = &rig.Program{Name: "kira-headless", Crate: "kira-headless"}

// passEnv is what the backend inherits from the test process; everything else it gets is set by
// the harness.
var passEnv = []string{"TMPDIR", "LANG", "LC_ALL", "USER", "LOGNAME", "SHELL"}

type backend struct {
	kind, path string
	// data is the block's program of the split backend.
	data string
}

// resolveBackend reads EnvBackend once per App.
func resolveBackend(t testing.TB, d *rig.Dirs) backend {
	t.Helper()
	switch v := os.Getenv(EnvBackend); {
	case v == "" || v == backendGo:
		return backend{kind: backendGo, path: goBackend.Path(t)}
	case v == backendSplit:
		return backend{kind: backendSplit, path: goBackend.Path(t), data: dataProgram.Path(t)}
	case v == backendEmpty:
		self, err := os.Executable()
		if err != nil {
			t.Fatal(err)
		}
		link := filepath.Join(d.Root, rig.EmptyBackend)
		if err := os.Symlink(self, link); err != nil {
			t.Fatal(err)
		}
		return backend{kind: backendEmpty, path: link}
	case v == backendRust:
		return backend{kind: backendRust, path: rustBackend.Path(t)}
	case v == backendReference:
		return backend{kind: backendReference, path: referenceBackend.Path(t)}
	case filepath.IsAbs(v):
		return backend{kind: "path", path: v}
	default:
		t.Fatalf("%s=%q: want go, split, rust, reference, empty or an absolute path", EnvBackend, v)
	}
	return backend{}
}

// process is one run of the backend.
type process struct {
	cmd    *exec.Cmd
	pid    int
	conn   *client.Conn
	stderr string // path

	exited chan struct{}
	// Set before exited closes.
	code    int
	waitErr error
	// expected is set, under App.mu, before the harness itself ends the process.
	expected bool

	// dialled closes once conn is set: a host call can arrive before Dial returned.
	dialled     chan struct{}
	firstWindow chan struct{}
	sawWindow   func()
}

func (a *App) env() []string {
	env := a.Dirs.Env()
	for _, name := range passEnv {
		if v, ok := os.LookupEnv(name); ok {
			env[name] = v
		}
	}
	if h := rig.DockerHost(); h != "" {
		env["DOCKER_HOST"] = h
	}
	secrets := "1"
	if a.noSecretStore {
		secrets = ""
	}
	env["KIRA_INSECURE_SECRETS"] = secrets
	env["KIRA_FAKE_SCEN"] = a.scenarioPath()
	env["KIRA_TEST_SIDECAR"] = "1"
	env[EnvOptions] = a.optionsPath()
	if a.backend.data != "" {
		env[envDataProgram] = a.backend.data
	}
	maps.Copy(env, a.extraEnv)
	out := make([]string, 0, len(env))
	for _, k := range slices.Sorted(maps.Keys(env)) {
		out = append(out, k+"="+env[k])
	}
	return out
}

// spawn starts the backend and dials it.
func (a *App) spawn(restarted bool) *process {
	a.t.Helper()
	p, err := a.start(restarted, false)
	if err != nil {
		a.expectEnd(p)
		_ = p.cmd.Process.Kill()
		<-p.exited
		a.t.Fatalf("dial backend: %v\n%s", err, tail(p.stderr))
	}
	return p
}

// start runs the backend and greets it; the error is the greeting's. ending says the backend may
// end on its own.
func (a *App) start(restarted, ending bool) (*process, error) {
	a.t.Helper()
	p, out, in, gen := a.launch(restarted, ending)
	stuck := time.AfterFunc(helloTimeout, func() { _ = p.cmd.Process.Kill() })
	conn, err := client.Dial(out, sentTap{in, a}, a.clientOptions(p, gen))
	stuck.Stop()
	if err != nil {
		return p, err
	}
	a.mu.Lock()
	p.conn = conn
	a.mu.Unlock()
	close(p.dialled)
	return p, nil
}

// launch starts the backend undialled. The exit watcher fails the test when it ends unasked.
func (a *App) launch(restarted, ending bool) (*process, *os.File, *os.File, int) {
	a.t.Helper()
	a.writeOptions()
	a.mu.Lock()
	a.generation++
	a.mu.Unlock()
	p := &process{
		exited: make(chan struct{}), dialled: make(chan struct{}), firstWindow: make(chan struct{}),
		expected: ending,
		stderr:   filepath.Join(a.Root, fmt.Sprintf("backend-%d.stderr", a.generation)),
	}
	p.sawWindow = sync.OnceFunc(func() { close(p.firstWindow) })
	errFile, err := os.Create(p.stderr)
	if err != nil {
		a.t.Fatal(err)
	}
	defer errFile.Close()
	inRead, inWrite, err := os.Pipe()
	if err != nil {
		a.t.Fatal(err)
	}
	outRead, outWrite, err := os.Pipe()
	if err != nil {
		a.t.Fatal(err)
	}
	var args []string
	if restarted {
		args = append(args, restartedFlag)
	}
	p.cmd = exec.Command(a.backend.path, args...)
	p.cmd.Env, p.cmd.Dir = a.env(), a.Root
	p.cmd.Stdin, p.cmd.Stdout, p.cmd.Stderr = inRead, outWrite, errFile
	p.cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	err = p.cmd.Start()
	_ = inRead.Close()
	_ = outWrite.Close()
	if err != nil {
		a.t.Fatalf("start backend %s: %v", a.backend.path, err)
	}
	p.pid = p.cmd.Process.Pid
	a.mu.Lock()
	a.procs = append(a.procs, p)
	a.cur = p
	gen := a.generation
	a.mu.Unlock()

	a.watchers.Go(func() {
		err := p.cmd.Wait()
		p.code, p.waitErr = p.cmd.ProcessState.ExitCode(), err
		a.mu.Lock()
		expected := p.expected
		a.mu.Unlock()
		close(p.exited)
		if !expected {
			a.t.Errorf("backend (pid %d) ended unasked with code %d: %v\n%s", p.pid, p.code, p.waitErr, tail(p.stderr))
		}
	})
	return p, outRead, inWrite, gen
}

func (a *App) expectEnd(p *process) {
	a.mu.Lock()
	defer a.mu.Unlock()
	p.expected = true
}

// waitExit waits for p's end and closes the connection once its output was read to the end.
func (a *App) waitExit(p *process) {
	a.t.Helper()
	select {
	case <-p.exited:
	case <-time.After(exitTimeout):
		a.stuck(p, "the backend did not exit")
		<-p.exited
	}
	if p.conn != nil {
		select {
		case <-p.conn.Done():
		case <-time.After(5 * time.Second):
			// A child the backend left holds its output open.
		}
		_ = p.conn.Close()
	}
}

// stuck fails the test and makes the backend print its goroutines.
func (a *App) stuck(p *process, what string) {
	a.expectEnd(p)
	_ = p.cmd.Process.Signal(syscall.SIGQUIT)
	select {
	case <-p.exited:
	case <-time.After(10 * time.Second):
		_ = p.cmd.Process.Kill()
		<-p.exited
	}
	raw, _ := os.ReadFile(p.stderr)
	a.t.Errorf("%s\n%s", what, raw)
}

// killAll ends every process group this App started and, on Linux, whatever still carries this
// home in its environment (the runner daemon and its sessions leave the group).
func (a *App) killAll() {
	a.mu.Lock()
	procs := slices.Clone(a.procs)
	a.mu.Unlock()
	for _, p := range procs {
		a.expectEnd(p)
		_ = syscall.Kill(-p.pid, syscall.SIGKILL)
	}
	marker := []byte("KIRA_SPACE_HOME=" + a.SpaceHome + "\x00")
	entries, err := os.ReadDir("/proc")
	if errors.Is(err, fs.ErrNotExist) {
		return
	}
	for _, e := range entries {
		pid, err := strconv.Atoi(e.Name())
		if err != nil || pid == os.Getpid() {
			continue
		}
		environ, err := os.ReadFile(filepath.Join("/proc", e.Name(), "environ"))
		if err == nil && bytes.Contains(environ, marker) {
			_ = syscall.Kill(pid, syscall.SIGKILL)
		}
	}
}

// tail is the last 100 lines of the file.
func tail(path string) string {
	raw, err := os.ReadFile(path)
	if err != nil {
		return err.Error()
	}
	lines := strings.Split(strings.TrimRight(string(raw), "\n"), "\n")
	return strings.Join(lines[max(0, len(lines)-100):], "\n")
}

// logErrors is the error lines of the app's log files.
func (a *App) logErrors() string {
	var out []string
	files, _ := filepath.Glob(filepath.Join(a.SpaceHome, "logs", "*.log"))
	for _, f := range files {
		raw, err := os.ReadFile(f)
		if err != nil {
			continue
		}
		for line := range strings.Lines(string(raw)) {
			if strings.Contains(line, "ERROR") {
				out = append(out, strings.TrimRight(line, "\n"))
			}
		}
	}
	return strings.Join(out[max(0, len(out)-100):], "\n")
}
