package runnertest

import (
	"context"
	"fmt"
	"os"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/kiragit"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// Helper modes of the test binary, run by git as the command of an ext:: URL.
const (
	// PackClientArg: `<exe> pack-client <state> <service> <repo>` is a desktop-side bridge. It
	// opens a PackStream to the daemon in <state> and pipes stdin and stdout through it.
	PackClientArg = "pack-client"
	// KiraGitArg: `<exe> kira-git <args>` is the host-side kira-git command, talking to the daemon
	// named by EnvState.
	KiraGitArg = "kira-git"
	// EnvPackCut makes pack-client cut its link after that many bytes read from the daemon.
	EnvPackCut = "KIRA_PACKTEST_CUT"
	// EnvState names the daemon pack-bridge talks to (the same name the real kira-runner reads).
	EnvState = "KIRA_RUNNER_STATE"
)

type stdout struct{ f *os.File }

func (s stdout) Write(p []byte) (int, error) { return s.f.Write(p) }
func (s stdout) Close() error                { return s.f.Close() }

// runPackBridge acts as `kira-runner pack-bridge <service> desktop:<repoId>` on the host.
func runPackBridge(args []string) int {
	if len(args) != 2 || !strings.HasPrefix(args[1], "desktop:") {
		return 2
	}
	tr := transport.UnixSocket{Path: daemon.SockPath(os.Getenv(EnvState))}
	err := client.RunPackBridge(context.Background(), tr, args[0], strings.TrimPrefix(args[1], "desktop:"), os.Getenv("GIT_PROTOCOL"), os.Stdin, stdout{os.Stdout})
	if err != nil {
		fmt.Fprintln(os.Stderr, "pack-bridge:", err)
		return 1
	}
	return 0
}

// runKiraGit acts as `kira-git` on the host, in the current directory.
func runKiraGit(args []string) int {
	cwd, err := os.Getwd()
	if err != nil {
		return 1
	}
	return kiragit.Run(context.Background(), os.Getenv(EnvState), cwd, args, os.Stdout, os.Stderr)
}

func runPackClient(args []string) int {
	if len(args) != 3 {
		return 2
	}
	var tr transport.Transport = transport.UnixSocket{Path: daemon.SockPath(args[0])}
	if cut, _ := strconv.Atoi(os.Getenv(EnvPackCut)); cut > 0 {
		plan := Plan{Kind: KindCut, After: cut}
		tr = &Transport{Inner: tr, Plans: func(int) Plan { return plan }, Seed: 1}
	}
	ctx := context.Background()
	conn, err := client.Dial(ctx, tr, client.Options{KiraVersion: "pack-client"})
	if err != nil {
		fmt.Fprintln(os.Stderr, "pack-client:", err)
		return 1
	}
	defer conn.Close()
	pc, err := conn.PackStream(ctx, args[1], args[2], os.Getenv("GIT_PROTOCOL"))
	if err != nil {
		fmt.Fprintln(os.Stderr, "pack-client:", err)
		return 1
	}
	defer pc.Close()
	if err := pack.Relay(ctx, stdioPair{os.Stdin, stdout{os.Stdout}}, pc, 0); err != nil {
		fmt.Fprintln(os.Stderr, "pack-client:", err)
		return 1
	}
	return 0
}

type stdioPair struct {
	r *os.File
	w stdout
}

func (s stdioPair) Read(b []byte) (int, error)  { return s.r.Read(b) }
func (s stdioPair) Write(b []byte) (int, error) { return s.w.Write(b) }
func (s stdioPair) CloseWrite() error           { return s.w.Close() }
func (s stdioPair) Close() error                { return s.w.Close() }
