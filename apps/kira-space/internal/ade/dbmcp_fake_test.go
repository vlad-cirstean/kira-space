package ade

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
)

// fakeDbMcp stands in for the session pool; db_mcp is on by default, so a board without one fails
// every launch.
type fakeDbMcp struct{}

func (fakeDbMcp) Grant(context.Context, door.SessionGrant) (door.Grant, error) {
	return door.Grant{Name: "kira-studio-session", URL: "http://127.0.0.1:1/mcp"}, nil
}

func (fakeDbMcp) Release(context.Context, door.GrantRef) (door.Empty, error) {
	return door.Empty{}, nil
}

func (fakeDbMcp) Restore(context.Context, door.SessionRef) (door.Restored, error) {
	return door.Restored{}, nil
}

func (fakeDbMcp) Keep(context.Context, door.SessionSet) (door.Empty, error) { return door.Empty{}, nil }

func (fakeDbMcp) Port(context.Context, door.Empty) (door.SessionPort, error) {
	return door.SessionPort{}, nil
}
