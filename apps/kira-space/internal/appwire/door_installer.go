package appwire

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/harness"
)

type installerDoor struct{ installer harness.MCPInstaller }

func (d installerDoor) Status(context.Context, door.Empty) (door.InstallStatus, error) {
	return door.InstallStatus(d.installer.Status()), nil
}

func (d installerDoor) Command(_ context.Context, s door.InstallServer) (door.InstallCommand, error) {
	return door.InstallCommand{Command: d.installer.Command(s.Name, s.URL, s.HelperPath)}, nil
}

func (d installerDoor) Install(ctx context.Context, s door.InstallServer) (door.InstallResult, error) {
	return door.InstallResult(d.installer.Install(ctx, s.Name, s.URL, s.HelperPath)), nil
}
