package flowharness

import (
	"context"
	"fmt"
	"sync/atomic"
	"time"

	"github.com/moby/moby/client"

	"github.com/kirathecat/kira-studio/internal/docker"
)

// BootGen simulates daemon restarts for the restore tracker; Bump gives the probe a new boot id.
type BootGen struct {
	gen atomic.Int64
	at  atomic.Int64
}

func (b *BootGen) Bump() {
	b.at.Store(time.Now().UnixMilli())
	b.gen.Add(1)
}

func (b *BootGen) Probe() docker.BootProbe {
	return func(ctx context.Context, cli *client.Client) (string, int64, error) {
		id, at, err := docker.BridgeBootProbe(ctx, cli)
		if err != nil || b.gen.Load() == 0 {
			return id, at, err
		}
		return fmt.Sprintf("%s#%d", id, b.gen.Load()), b.at.Load(), nil
	}
}
