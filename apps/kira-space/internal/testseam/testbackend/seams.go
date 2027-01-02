//go:build kiratest

package testbackend

import (
	"context"
	"log/slog"
	"time"

	"github.com/moby/moby/client"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/editorlaunch"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/filehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostadapter"
	"github.com/kirathecat/kira-studio/internal/toolexec"
)

// ask makes one host call. A test may hold the answer, so only ctx ends it.
func ask[R any](ctx context.Context, host hostadapter.Caller, method string, args any) (R, error) {
	var out R
	err := host.Call(ctx, method, args, &out)
	return out, err
}

// send is ask for a call with no result.
func send(ctx context.Context, host hostadapter.Caller, method string, args any) error {
	return host.Call(ctx, method, args, nil)
}

// quiet logs a failed call of a seam that has no error to return; the test's side reports it too.
func quiet(method string, err error) {
	if err != nil {
		slog.Warn("test seam", "scope", "testseam", "method", method, "err", err)
	}
}

func (b *Backend) hostSeams(o *appwire.Options) {
	s := b.doc.HostSeams
	if s.Editor {
		o.Editor = editorSeam{b.host}
	}
	if s.ImageClipboard {
		o.ImageClipboard = clipboardSeam{b.host}
	}
	if s.KeepAwake {
		o.KeepAwakeDriver = keepAwakeSeam{b.host}
	}
	if s.OSAuth {
		o.Authorizer = localauth.New(time.Now, b.evaluate, b.available)
	}
	if s.McpInstaller {
		o.McpInstaller = installerSeam{b.host}
	}
	if s.FileHandlers {
		o.FileHandlers = handlerSeam{b.host}
	}
	if s.WindowFocus {
		o.WindowFocus = focusSeam{b.host}
	}
}

type editorSeam struct{ host hostadapter.Caller }

func (s editorSeam) Open(paths []string) error {
	out, err := ask[testseam.EditorOpenResult](context.Background(), s.host, testseam.EditorOpen, testseam.EditorOpenArgs{Paths: paths})
	if err == nil && out.Missing {
		return editorlaunch.ErrNotFound
	}
	return err
}

type clipboardSeam struct{ host hostadapter.Caller }

func (s clipboardSeam) MultiImage() bool {
	out, err := ask[testseam.ImageClipboardMultiResult](context.Background(), s.host, testseam.ImageClipboardMulti, nil)
	quiet(testseam.ImageClipboardMulti, err)
	return out.Multi
}

func (s clipboardSeam) WriteImages(paths []string) error {
	return send(context.Background(), s.host, testseam.ImageClipboardWrite, testseam.ImageClipboardWriteArgs{Paths: paths})
}

type keepAwakeSeam struct{ host hostadapter.Caller }

func (s keepAwakeSeam) Acquire() error {
	return send(context.Background(), s.host, testseam.KeepAwakeAcquire, nil)
}

func (s keepAwakeSeam) Release() {
	quiet(testseam.KeepAwakeRelease, send(context.Background(), s.host, testseam.KeepAwakeRelease, nil))
}

func (keepAwakeSeam) Supported() bool { return true }

func (b *Backend) available() bool {
	out, err := ask[testseam.OSAuthAvailableResult](context.Background(), b.host, testseam.OSAuthAvailable, nil)
	quiet(testseam.OSAuthAvailable, err)
	return out.Available
}

func (b *Backend) evaluate(reason string) (localauth.Outcome, error) {
	out, err := ask[testseam.OSAuthEvaluateResult](context.Background(), b.host, testseam.OSAuthEvaluate, testseam.OSAuthEvaluateArgs{Reason: reason})
	if err != nil {
		return localauth.Unavailable, err
	}
	return localauth.Outcome(out.Outcome), nil
}

// installerSeam never touches the real agent config. Status and Command need no fake.
type installerSeam struct{ host hostadapter.Caller }

func (installerSeam) Status() harness.InstallStatus { return harness.InstallStatus{} }

func (s installerSeam) Install(ctx context.Context, name, url, helperPath string) harness.InstallResult {
	out, err := ask[testseam.McpInstallResult](ctx, s.host, testseam.McpInstallerInstall, testseam.McpInstallArgs{Name: name, URL: url, HelperPath: helperPath})
	if err != nil {
		return harness.InstallResult{Outcome: harness.OutcomeInstallFailed, Detail: err.Error()}
	}
	return harness.InstallResult{Outcome: out.Outcome, Detail: out.Detail, Probed: out.Probed}
}

func (s installerSeam) Registered(ctx context.Context, name string) (bool, error) {
	out, err := ask[testseam.McpRegisteredResult](ctx, s.host, testseam.McpInstallerRegistered, testseam.McpRegisteredArgs{Name: name})
	return out.Registered, err
}

func (installerSeam) Command(name, url, helperPath string) string {
	return claude.New().MCPInstaller().Command(name, url, helperPath)
}

type handlerSeam struct{ host hostadapter.Caller }

func (handlerSeam) Supported() bool { return true }

func (s handlerSeam) Resolve(ext string) (string, bool) {
	out, err := ask[testseam.FileHandlersResolveResult](context.Background(), s.host, testseam.FileHandlersResolve, testseam.FileHandlersResolveArgs{Ext: ext})
	if err != nil {
		quiet(testseam.FileHandlersResolve, err)
		return "", true
	}
	return out.UTI, out.Dynamic
}

func (s handlerSeam) Default(uti string) (filehandlers.App, error) {
	out, err := ask[testseam.FileHandlersAppResult](context.Background(), s.host, testseam.FileHandlersDefault, testseam.FileHandlersDefaultArgs{UTI: uti})
	return convert[filehandlers.App](out.App), err
}

func (s handlerSeam) SetDefault(uti, appPath string) error {
	return send(context.Background(), s.host, testseam.FileHandlersSetDefault, testseam.FileHandlersSetDefaultArgs{UTI: uti, AppPath: appPath})
}

func (s handlerSeam) Self() filehandlers.App {
	out, err := ask[testseam.FileHandlersAppResult](context.Background(), s.host, testseam.FileHandlersSelf, nil)
	quiet(testseam.FileHandlersSelf, err)
	return convert[filehandlers.App](out.App)
}

type focusSeam struct{ host hostadapter.Caller }

func (s focusSeam) Focused(key string) bool {
	out, err := ask[testseam.WindowFocusedResult](context.Background(), s.host, testseam.WindowFocusFocused, testseam.WindowFocusArgs{Key: key})
	quiet(testseam.WindowFocusFocused, err)
	return out.Focused
}

func (s focusSeam) Focus(key string) bool {
	out, err := ask[testseam.WindowFocusResult](context.Background(), s.host, testseam.WindowFocusFocus, testseam.WindowFocusArgs{Key: key})
	quiet(testseam.WindowFocusFocus, err)
	return out.Found
}

// azSeam is az found and run by the test.
type azSeam struct{ host hostadapter.Caller }

func (s azSeam) Locate(name string) (string, []string, bool) {
	out, err := ask[testseam.AzLocateResult](context.Background(), s.host, testseam.AzLocate, testseam.AzLocateArgs{Name: name})
	quiet(testseam.AzLocate, err)
	return out.Path, out.Probed, out.Found
}

func (s azSeam) Run(ctx context.Context, path string, args []string) ([]byte, error) {
	out, err := ask[testseam.AzRunResult](ctx, s.host, testseam.AzRun, testseam.AzRunArgs{Path: path, Args: args})
	if err != nil {
		return nil, err
	}
	if out.Failed {
		return out.Stdout, &toolexec.ExecError{ExitCode: out.ExitCode, Stderr: out.Stderr}
	}
	return out.Stdout, nil
}

// bootProbe hands the test the engine's real boot marker and returns what it answers.
func bootProbe(host hostadapter.Caller) docker.BootProbe {
	return func(ctx context.Context, cli *client.Client) (string, int64, error) {
		id, at, err := docker.BridgeBootProbe(ctx, cli)
		if err != nil {
			return id, at, err
		}
		out, err := ask[testseam.DockerBoot](ctx, host, testseam.DockerBootProbe, testseam.DockerBoot{ID: id, AtMs: at})
		return out.ID, out.AtMs, err
	}
}
