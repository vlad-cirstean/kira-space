package opencode

import (
	"bytes"
	"context"
	"fmt"
	"os"
	"os/exec"
	"strings"
	"sync"
	"time"

	"golang.org/x/sync/singleflight"

	"github.com/kirathecat/kira-studio/internal/loginshell"
)

const modelListTimeout = 30 * time.Second

var modelListTTL = 5 * time.Minute

// modelCache holds the last `opencode models` list; ids depend on the user's logins, so it is
// listed, never hard-coded.
type modelCache struct {
	mu     sync.Mutex
	ids    []string
	at     time.Time
	flight singleflight.Group
}

// ListModels is the `provider/model` ids `opencode models` prints, cached for modelListTTL.
func (p *Provider) ListModels(ctx context.Context, _ string) ([]string, error) {
	c := &p.models
	c.mu.Lock()
	if len(c.ids) > 0 && time.Since(c.at) < modelListTTL {
		ids := append([]string(nil), c.ids...)
		c.mu.Unlock()
		return ids, nil
	}
	c.mu.Unlock()
	flightCtx := context.WithoutCancel(ctx)
	ch := c.flight.DoChan("models", func() (any, error) {
		ids, err := p.runModels(flightCtx)
		if err != nil {
			return nil, err
		}
		c.mu.Lock()
		c.ids, c.at = ids, time.Now()
		c.mu.Unlock()
		return ids, nil
	})
	select {
	case <-ctx.Done():
		return nil, ctx.Err()
	case r := <-ch:
		if r.Err != nil {
			return nil, r.Err
		}
		return append([]string(nil), r.Val.([]string)...), nil
	}
}

func (p *Provider) runModels(ctx context.Context) ([]string, error) {
	if _, err := p.Locate(ctx, ""); err != nil {
		return nil, err
	}
	ctx, cancel := context.WithTimeout(ctx, modelListTimeout)
	defer cancel()
	out, err := p.loginOutput(ctx, "", "exec opencode models")
	if err != nil {
		return nil, fmt.Errorf("opencode models: %w", err)
	}
	return parseModels(out), nil
}

// loginOutput runs script in the user's login shell with the scrubbed environment and returns
// its stdout.
func (p *Provider) loginOutput(ctx context.Context, dir, script string) (string, error) {
	shell, login := loginshell.ResolveShell(os.Getenv, loginshell.IsExecutableFile)
	argv := loginshell.BuildArgv(shell, login, script)
	cmd := exec.CommandContext(ctx, argv[0], argv[1:]...)
	cmd.Dir = dir
	cmd.Env = p.ScrubEnv(os.Environ())
	var out bytes.Buffer
	cmd.Stdout = &out
	err := cmd.Run()
	return out.String(), err
}

// parseModels keeps the `provider/model` lines.
func parseModels(out string) []string {
	var ids []string
	for _, l := range strings.Split(out, "\n") {
		l = strings.TrimSpace(l)
		if strings.Contains(l, "/") && !strings.ContainsAny(l, " \t") {
			ids = append(ids, l)
		}
	}
	return ids
}
