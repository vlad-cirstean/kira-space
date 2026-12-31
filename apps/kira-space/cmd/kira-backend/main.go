// kira-backend is Kira Space's backend without a window toolkit: the desktop shell starts it and
// talks to it over stdin and stdout (docs/architecture/gpui-backend.md).
package main

import (
	"fmt"
	"log/slog"
	"os"
	"os/signal"
	"runtime"
	"slices"
	"sync"
	"syscall"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appboot"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo"
	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostadapter"
	"github.com/kirathecat/kira-studio/internal/startupfail"
	"github.com/kirathecat/kira-studio/internal/wireschema"
)

// restartedFlag is the shell's mark on a backend that replaces a crashed one.
const restartedFlag = "--restarted"

func main() {
	if code, ok := appwire.RunArgvShim(os.Args); ok {
		os.Exit(code)
	}
	// Lets packaging checks read the stamped version: -trimpath drops the ldflags from build info.
	if len(os.Args) == 2 && os.Args[1] == "--version" {
		fmt.Println(buildinfo.Version)
		return
	}
	os.Exit(run())
}

func run() int {
	shell := shellPID()
	in, out, err := sidecar.ReserveStdio()
	if err != nil {
		fmt.Fprintln(os.Stderr, "kira-backend:", err)
		return 1
	}
	signals := make(chan os.Signal, 1)
	signal.Notify(signals, syscall.SIGTERM, os.Interrupt)
	// A shell that died takes stderr with it; a log write must not kill the teardown.
	signal.Notify(make(chan os.Signal, 1), syscall.SIGPIPE)

	reporter := appboot.NewReporter()
	boot, owned := appboot.Start(reporter)
	if !owned {
		fmt.Fprintln(os.Stderr, "kira-backend: another instance already owns this home")
		return 1
	}
	defer runtime.KeepAlive(boot) // the instance lock lives with it

	server := sidecar.NewServer(sidecar.Options{In: in, Out: out, Schema: wireschema.Hash, Version: buildinfo.Version})
	server.Start()

	options := buildOptions(boot, server)
	test := newTestBuild(server)
	options.UpdateWaitPID = shell
	// After Start, which lets the hello out: a keychain prompt has no time limit, and no window
	// exists yet, so a quit must still end the wait.
	keyed, err := server.Await(func() { options.Cipher = appboot.NewCipher() }, signals,
		func() error { return hostadapter.Exit(server) })
	if !keyed {
		return exitCode(err)
	}
	if err := test.options(&options); err != nil {
		reporter.Fatal(startupfail.StepSettings, err)
	}
	wired, err := appwire.Build(options)
	if err != nil {
		reporter.Fatal(startupfail.StepSettings, err)
	}
	test.wire(wired)
	quit := make(chan struct{})
	var quitOnce sync.Once
	wired.Quitter.Attach(func() {
		if wired.Quitter.ShouldQuit() {
			quitOnce.Do(func() { close(quit) })
		}
	})
	wired.StartMobile()

	handlers, windows := bind(boot, wired, server, test)
	// Register the windows before any report or OS event is handled: a restarted backend's shell
	// already has them, so a close in between would skip the unsaved prompt, and on a fresh start a
	// reopen or note click would find no window and open a second one.
	openFirstWindows(boot, windows, slices.Contains(os.Args[1:], restartedFlag))
	server.Serve(handlers)

	return exitCode(server.Run(sidecar.Lifetime{
		Quit: quit, Signals: signals,
		Shutdown: wired.Quitter.Shutdown,
		Services: wired.Bound(),
		Exit:     func() error { return hostadapter.Exit(server) },
	}))
}

// exitCode reports what broke the shell connection; nil is a clean end.
func exitCode(err error) int {
	if err != nil {
		slog.Error("shell connection failed", "scope", "sidecar", "err", err)
		fmt.Fprintln(os.Stderr, "kira-backend:", err)
		return 1
	}
	return 0
}

// shellPID is the process an update must outlive: the shell, not this backend. Read at start,
// before a dead shell reparents us. A parent of 1 means no shell, so the backend waits for itself.
func shellPID() int {
	if parent := os.Getppid(); parent > 1 {
		return parent
	}
	return 0
}
