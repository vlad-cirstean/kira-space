package main

import (
	"context"
	"slices"

	goblock "github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/doorwire"
	"github.com/kirathecat/kira-studio/internal/logging"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

// buildBlock assembles the Go block over the core's doors and starts it.
func buildBlock(ctx context.Context, o blockOptions) (*block, error) {
	surface, err := goblock.New(goblock.Options{
		DB: o.DB, Cipher: o.Cipher, Home: o.Home, Port: blockPort(), Out: coreOut(o.Core),
	})
	if err != nil {
		return nil, err
	}
	// The core applies the level to its own log only.
	settings, err := o.Core.Settings.Get(ctx, door.Empty{})
	if err != nil {
		return nil, err
	}
	logging.SetLevel(settings.LogLevel)
	doors := doorwire.Block(surface.In)
	doors.Settings = leveled{surface.In.Settings}
	// Before the block starts serving agents.
	services := slices.Concat(surface.Services, extraServices(surface.Local))
	if _, err := surface.In.Life.Start(ctx, door.LifeStart{Texts: o.Texts}); err != nil {
		return nil, err
	}
	return &block{
		Doors:    doors,
		Services: services,
		Streams: map[string]func(sidecar.Stream){
			bridge.StreamName: func(conn sidecar.Stream) { surface.Engine(conn, true) },
		},
		Close: func() { _, _ = surface.In.Life.Stop(context.Background(), door.Empty{}) },
	}, nil
}

// leveled follows the saved log level.
type leveled struct{ in.Settings }

func (l leveled) Changed(ctx context.Context, s door.Settings) (door.Empty, error) {
	logging.SetLevel(s.LogLevel)
	return l.Settings.Changed(ctx, s)
}

func coreOut(c doorwire.Core) blockcore.Out {
	return blockcore.Out{
		Events: c.Events, Settings: c.Settings, Ops: c.Ops, Scripts: c.Scripts, Git: c.Git,
		Installer: c.Installer, Auth: c.Auth, Docker: c.Docker, Tasks: c.Tasks, UserEnv: c.UserEnv,
		Approvals: c.Approvals, Prompts: c.Prompts, DbOps: c.DbOps, Connections: c.Connections,
		Processes: c.Processes,
	}
}
