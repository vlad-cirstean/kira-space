//go:build kiratest

package testbackend

import (
	"context"
	"runtime"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles/apifilestest"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/configsync"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

func (t *Test) Counts(context.Context) (testseam.CountsResult, error) {
	// Finished goroutines of a dropped object end once it is collected.
	runtime.GC()
	return testseam.CountsResult{Goroutines: runtime.NumGoroutine(), HeldRepos: t.w().Git.Registry().Held()}, nil
}

func (t *Test) SyncApiFiles(context.Context) error {
	t.w().Block.ApiFiles.Sync()
	t.w().Block.EnvFiles.Sync()
	return nil
}

func (t *Test) seeder() apifilestest.Seeder {
	return apifilestest.Seeder{Store: t.w().Block.ApiFiles, Env: t.w().Block.EnvFiles}
}

func seedVars(in []testseam.SeedVariable) []apifilestest.Var {
	out := make([]apifilestest.Var, len(in))
	for i, v := range in {
		out[i] = apifilestest.Var(v)
	}
	return out
}

func (t *Test) SeedCollection(_ context.Context, a testseam.SeedCollectionArgs) (testseam.SeedResult, error) {
	file, err := t.seeder().AddCollection(a.Name, environments.Binding(a.Binding), seedVars(a.Variables)...)
	return testseam.SeedResult{File: file}, ipcerr.Wrap(err)
}

func (t *Test) SeedEnvironment(_ context.Context, a testseam.SeedEnvironmentArgs) (testseam.SeedResult, error) {
	file, err := t.seeder().AddEnvironment(a.Name, seedVars(a.Variables)...)
	return testseam.SeedResult{File: file}, ipcerr.Wrap(err)
}

// writeHold stops one file write of a shared config apply until it is released.
type writeHold struct {
	left     int
	reached  chan string
	released chan struct{}
}

func (b *Backend) configSyncWrite(path string, data []byte) error {
	b.mu.Lock()
	h := b.writeHold
	if h != nil {
		h.left--
		if h.left > 0 {
			h = nil
		} else {
			b.writeHold = nil
		}
	}
	b.mu.Unlock()
	if h != nil {
		h.reached <- path
		<-h.released
	}
	return configsync.HostWrite(path, data)
}

func (t *Test) HoldConfigSyncWrite(_ context.Context, a testseam.HoldConfigSyncWriteArgs) (testseam.HoldArgs, error) {
	if a.N < 1 {
		return testseam.HoldArgs{}, refused("n counts writes from 1")
	}
	b := t.b
	if b.doc == nil {
		return testseam.HoldArgs{}, refused("no options document")
	}
	h := &writeHold{left: a.N, reached: make(chan string, 1), released: make(chan struct{})}
	id := b.hold(func() {
		b.mu.Lock()
		if b.writeHold == h {
			b.writeHold = nil
		}
		b.mu.Unlock()
		close(h.released)
	})
	b.mu.Lock()
	defer b.mu.Unlock()
	b.writeHold, b.reached[id] = h, h.reached
	return testseam.HoldArgs{ID: id}, nil
}

// WaitConfigSyncWrite answers once the held write was reached; ask once per hold.
func (t *Test) WaitConfigSyncWrite(ctx context.Context, a testseam.HoldArgs) (testseam.ConfigSyncWriteResult, error) {
	t.b.mu.Lock()
	reached := t.b.reached[a.ID]
	t.b.mu.Unlock()
	if reached == nil {
		return testseam.ConfigSyncWriteResult{}, refused("no such write hold")
	}
	select {
	case path := <-reached:
		return testseam.ConfigSyncWriteResult{Path: path}, nil
	case <-ctx.Done():
		return testseam.ConfigSyncWriteResult{}, ctx.Err()
	}
}
