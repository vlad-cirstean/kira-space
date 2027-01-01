// Command kira-data runs the Go block (database tools, API client, database MCP server) for the
// core, over its pipe only. Rows live in data.db; the storage key comes in with DoorLife.Start.
package main

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"os/signal"
	"sync"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo"
	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
	"github.com/kirathecat/kira-studio/internal/wireschema"
)

// exitWait bounds the call that tells the core a quit is done.
const exitWait = 5 * time.Second

// unbuilt stands where the block is assembled: a program without one fails its Start.
func unbuilt(context.Context, blockOptions) (*block, error) {
	return nil, errors.New("kira-data: this build carries no block")
}

func main() {
	// Lets packaging checks read the stamped version: -trimpath drops the ldflags from build info.
	if len(os.Args) == 2 && os.Args[1] == "--version" {
		fmt.Println(buildinfo.Version)
		return
	}
	os.Exit(run(unbuilt))
}

func run(newBlock newBlockFunc) int {
	in, out, err := sidecar.ReserveStdio()
	if err != nil {
		fmt.Fprintln(os.Stderr, "kira-data:", err)
		return 1
	}
	signals := make(chan os.Signal, 1)
	signal.Notify(signals, syscall.SIGTERM, os.Interrupt)
	// A core that died takes stderr with it; a log write must not kill the teardown.
	signal.Notify(make(chan os.Signal, 1), syscall.SIGPIPE)

	server := sidecar.NewServer(sidecar.Options{In: in, Out: out, Schema: wireschema.Hash, Version: buildinfo.Version})
	p := newProgram(server, newBlock)
	server.Early(sidecar.NewBindings([]any{DoorLife{p}}), p.answered)
	server.Start()

	exit := func() error {
		ctx, cancel := context.WithTimeout(context.Background(), exitWait)
		defer cancel()
		return server.Call(ctx, hostcall.AppExit, hostcall.Empty{}, nil)
	}
	// Only Start is answered until it settles; a quit, a lost core or a signal ends the wait.
	settled, err := server.Await(func() { <-p.settled }, signals, exit)
	if !settled {
		return exitCode(err)
	}
	quit := make(chan struct{})
	var quitOnce sync.Once
	handlers, services := p.handlers()
	handlers.Quit = func() { quitOnce.Do(func() { close(quit) }) }
	server.Serve(handlers)
	return exitCode(server.Run(sidecar.Lifetime{
		Quit: quit, Signals: signals, Shutdown: p.stop, Services: services, Exit: exit,
	}))
}

// exitCode reports what broke the connection to the core; nil is a clean end.
func exitCode(err error) int {
	if err != nil {
		slog.Error("core connection failed", "scope", "sidecar", "err", err)
		fmt.Fprintln(os.Stderr, "kira-data:", err)
		return 1
	}
	return 0
}
