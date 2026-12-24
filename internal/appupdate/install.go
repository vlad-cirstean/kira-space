package appupdate

import (
	"bufio"
	"context"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/releaseline"
)

const (
	// InstallScriptURL is fetched fresh on every Stage call, never bundled (see Installer).
	InstallScriptURL = "https://raw.githubusercontent.com/vlad-cirstean/kira-space/main/scripts/install.sh"
	installContract  = "# kira-install-contract: 2"
	maxScriptBytes   = 256 << 10
	scriptTimeout    = 30 * time.Second
	// stageTimeout is a backstop only: the script's `curl --speed-limit` aborts a stalled transfer
	// long before.
	stageTimeout = 15 * time.Minute

	handoffGrace = 5 * time.Second
	// cancelGrace bounds Stage's wait for a SIGTERM'd group before SIGKILL.
	cancelGrace = 10 * time.Second
)

type installState int

const (
	stateIdle installState = iota
	stateStaging
	stateHandedOff
)

// The cost: an old app runs installer logic it never shipped with; the contract marker makes an
// incompatible future script fail closed.
type Installer struct {
	app     App
	running string
	// waitPID is the process the script waits for before it swaps the bundle.
	waitPID int

	// Seams. NewInstaller sets each to its real value; tests replace them directly (same package).
	fetch   func(ctx context.Context) ([]byte, error)
	logPath string
	shell   string // "/bin/sh"

	mu     sync.Mutex
	state  installState
	cancel context.CancelFunc
}

// NewInstaller builds an Installer over the real network fetch and shell; runningVersion is the
// dev-build guard. waitPID is the app's process when another one hosts this code; 0 means this one.
func NewInstaller(app App, runningVersion string, waitPID int) *Installer {
	if waitPID == 0 {
		waitPID = os.Getpid()
	}
	i := &Installer{
		app:     app,
		running: runningVersion,
		waitPID: waitPID,
		shell:   "/bin/sh",
		logPath: defaultLogPath(app.Name),
	}
	i.fetch = i.fetchScript
	return i
}

// DisplayLogPath is for the dialog only, never a filesystem call (literal "~"); it must match
// scripts/install.sh's $HOME/Library/Logs/<App name>/install.log.
func (i *Installer) DisplayLogPath() string {
	return filepath.Join("~", "Library", "Logs", i.app.Name, "install.log")
}

func defaultLogPath(appName string) string {
	home, err := os.UserHomeDir()
	if err != nil || home == "" {
		home = os.Getenv("HOME")
	}
	return filepath.Join(home, "Library", "Logs", appName, "install.log")
}

// Stage runs the installer detached in self-update mode (--tag), returning when the bundle is
// staged and verified (`staged <tag>`), before the swap.
func (i *Installer) Stage(ctx context.Context, tag string) error {
	if _, ok := releaseline.Version(tag); !ok {
		return ipcerr.T(ipcerr.CodeInternal, "backend.core.appUpdate.stageFailed.body", map[string]string{"cause": fmt.Sprintf("invalid release tag %q", tag)})
	}
	sctx, ok, err := i.begin(ctx)
	if !ok {
		return err
	}

	handedOff := false
	defer func() { i.finish(handedOff) }()

	body, err := i.fetch(sctx)
	if err == nil {
		err = validateScript(body)
	}
	if err != nil {
		return ipcerr.T(ipcerr.CodeInternal, "backend.core.appUpdate.downloadFailed.body", map[string]string{"cause": err.Error()})
	}

	scriptPath, err := writeScriptFile(body)
	if err != nil {
		return ipcerr.T(ipcerr.CodeInternal, "backend.core.appUpdate.stageFailed.body", map[string]string{"cause": err.Error()})
	}

	logFile, err := openLogFile(i.logPath, i.app.Name, i.running, i.waitPID)
	if err != nil {
		_ = os.Remove(scriptPath)
		return ipcerr.T(ipcerr.CodeInternal, "backend.core.appUpdate.logOpenFailed.body", map[string]string{"cause": err.Error()})
	}

	staged, stageErr := i.spawnAndAwait(sctx, scriptPath, tag, logFile)
	handedOff = staged
	return stageErr
}

func (i *Installer) begin(ctx context.Context) (sctx context.Context, ok bool, err error) {
	i.mu.Lock()
	defer i.mu.Unlock()
	if !isReleaseBuild(i.running) {
		return nil, false, ipcerr.T(ipcerr.CodeUnsupported, "backend.core.appUpdate.notRelease.body", nil)
	}
	if i.state != stateIdle {
		return nil, false, ipcerr.T(ipcerr.CodeConflict, "backend.core.appUpdate.inProgress.body", nil)
	}
	i.state = stateStaging
	sctx, cancel := context.WithTimeout(ctx, stageTimeout)
	i.cancel = cancel
	return sctx, true, nil
}

func (i *Installer) finish(handedOff bool) {
	i.mu.Lock()
	defer i.mu.Unlock()
	if i.cancel != nil {
		i.cancel()
		i.cancel = nil
	}
	if handedOff {
		i.state = stateHandedOff
	} else {
		i.state = stateIdle
	}
}

// Cancel acts only while staging: idle and handedOff (the swap must not stop) are no-ops.
func (i *Installer) Cancel() {
	i.mu.Lock()
	defer i.mu.Unlock()
	if i.state == stateStaging && i.cancel != nil {
		i.cancel()
	}
}

// fetchScript is Installer.fetch's implementation over checker.go's proxy-aware httpClient.
func (i *Installer) fetchScript(ctx context.Context) ([]byte, error) {
	ctx, cancel := context.WithTimeout(ctx, scriptTimeout)
	defer cancel()

	req, err := http.NewRequestWithContext(ctx, http.MethodGet, InstallScriptURL, nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("User-Agent", i.app.Name+"/"+i.running)

	resp, err := httpClient.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("unexpected status %d", resp.StatusCode)
	}

	// Read one byte past the limit so an over-size script is a clean error, not a truncation that
	// could still pass validateScript.
	body, err := io.ReadAll(io.LimitReader(resp.Body, maxScriptBytes+1))
	if err != nil {
		return nil, err
	}
	if len(body) > maxScriptBytes {
		return nil, fmt.Errorf("installer script exceeds %d bytes", maxScriptBytes)
	}
	return body, nil
}

func validateScript(body []byte) error {
	lines := strings.SplitN(string(body), "\n", 3)
	if len(lines) < 2 || lines[0] != "#!/bin/sh" {
		return errors.New("script does not start with '#!/bin/sh'")
	}
	if lines[1] != installContract {
		return fmt.Errorf("script's contract marker is %q, want %q — this app may be older than the installer it fetched", lines[1], installContract)
	}
	return nil
}

func writeScriptFile(body []byte) (string, error) {
	f, err := os.CreateTemp("", "kira-install-*.sh")
	if err != nil {
		return "", err
	}
	path := f.Name()
	if _, err := f.Write(body); err != nil {
		_ = f.Close()
		_ = os.Remove(path)
		return "", err
	}
	if err := f.Chmod(0o700); err != nil {
		_ = f.Close()
		_ = os.Remove(path)
		return "", err
	}
	if err := f.Close(); err != nil {
		_ = os.Remove(path)
		return "", err
	}
	return path, nil
}

// The returned file becomes the child's stdout and stderr, so the script's `log()` lands here.
func openLogFile(logPath, appName, running string, waitPID int) (*os.File, error) {
	if err := os.MkdirAll(filepath.Dir(logPath), 0o700); err != nil {
		return nil, err
	}
	if info, err := os.Stat(logPath); err == nil && info.Size() > 1<<20 {
		if err := os.Truncate(logPath, 0); err != nil {
			return nil, err
		}
	}
	f, err := os.OpenFile(logPath, os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0o600)
	if err != nil {
		return nil, err
	}
	header := fmt.Sprintf("---- %s self-update app=%s version=%s pid=%d wait-pid=%d ----\n",
		time.Now().UTC().Format(time.RFC3339), appName, running, os.Getpid(), waitPID)
	if _, err := f.WriteString(header); err != nil {
		_ = f.Close()
		return nil, err
	}
	return f, nil
}

func (i *Installer) spawnAndAwait(ctx context.Context, scriptPath, tag string, logFile *os.File) (staged bool, err error) {
	r, w, err := os.Pipe()
	if err != nil {
		_ = logFile.Close()
		return false, fmt.Errorf("create hand-off pipe: %w", err)
	}

	cmd := exec.Command(i.shell, scriptPath,
		"--wait-pid="+strconv.Itoa(i.waitPID),
		"--notify-fd=3",
		"--tag="+tag,
	)
	cmd.Stdin = nil
	cmd.Stdout = logFile
	cmd.Stderr = logFile
	cmd.ExtraFiles = []*os.File{w}
	cmd.Dir = "/"
	cmd.Env = os.Environ()
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}

	if startErr := cmd.Start(); startErr != nil {
		_ = r.Close()
		_ = w.Close()
		_ = logFile.Close()
		return false, fmt.Errorf("start installer: %w", startErr)
	}
	// The child holds its own copies of w and logFile; Go's CLOEXEC keeps every other fd (DB,
	// sockets) out.
	_ = w.Close()
	_ = logFile.Close()

	exited := make(chan error, 1)
	go func() { exited <- cmd.Wait() }()

	line := make(chan string, 1)
	go func() {
		defer r.Close()
		scanner := bufio.NewScanner(r)
		if scanner.Scan() {
			line <- scanner.Text()
			return
		}
		line <- ""
	}()

	select {
	case text := <-line:
		return i.handleLine(scriptPath, tag, text, exited)
	case <-ctx.Done():
		return false, i.handleCancel(scriptPath, cmd.Process.Pid, ctx, exited)
	}
}

func (i *Installer) handleLine(scriptPath, tag, text string, exited <-chan error) (bool, error) {
	if text == "staged "+tag {
		// sh holds its own open fd to the file; unlinking it here is safe.
		_ = os.Remove(scriptPath)
		return true, nil
	}
	select {
	case <-exited:
	case <-time.After(handoffGrace):
	}
	_ = os.Remove(scriptPath)
	cause := tailError(i.logPath)
	if strings.HasPrefix(text, "staged ") {
		cause = fmt.Sprintf("installer staged %s, want %s", strings.TrimPrefix(text, "staged "), tag)
	}
	return false, ipcerr.T(ipcerr.CodeInternal, "backend.core.appUpdate.installerStopped.body", map[string]string{"cause": cause})
}

func (i *Installer) handleCancel(scriptPath string, pid int, ctx context.Context, exited <-chan error) error {
	_ = procgroup.Kill(pid, syscall.SIGTERM)
	select {
	case <-exited:
	case <-time.After(cancelGrace):
		_ = procgroup.Kill(pid, syscall.SIGKILL)
		<-exited
	}
	_ = os.Remove(scriptPath)
	if errors.Is(ctx.Err(), context.DeadlineExceeded) {
		return ipcerr.T(ipcerr.CodeTimeout, "backend.core.appUpdate.timedOut.body", nil)
	}
	return ipcerr.T(ipcerr.CodeCancelled, "backend.core.appUpdate.canceled.body", nil)
}

// tailError returns the last ERROR: line (else last non-empty) of logPath's final 4 KiB, the
// dialog's failure detail.
func tailError(logPath string) string {
	data, err := readTail(logPath, 4<<10)
	if err != nil || len(data) == 0 {
		return "see " + logPath
	}
	lines := strings.Split(strings.TrimRight(string(data), "\n"), "\n")
	for idx := len(lines) - 1; idx >= 0; idx-- {
		if strings.HasPrefix(strings.TrimSpace(lines[idx]), "ERROR:") {
			return strings.TrimSpace(lines[idx])
		}
	}
	for idx := len(lines) - 1; idx >= 0; idx-- {
		if strings.TrimSpace(lines[idx]) != "" {
			return strings.TrimSpace(lines[idx])
		}
	}
	return "see " + logPath
}

func readTail(path string, n int64) ([]byte, error) {
	f, err := os.Open(path)
	if err != nil {
		return nil, err
	}
	defer f.Close()
	info, err := f.Stat()
	if err != nil {
		return nil, err
	}
	offset := int64(0)
	if info.Size() > n {
		offset = info.Size() - n
	}
	if _, err := f.Seek(offset, io.SeekStart); err != nil {
		return nil, err
	}
	return io.ReadAll(f)
}
