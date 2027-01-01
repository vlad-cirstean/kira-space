package appwire

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/loginshell"
)

type userEnvDoor struct{ env *loginshell.UserEnv }

func (d userEnvDoor) Get(context.Context, door.Empty) (door.UserEnv, error) {
	list := d.env.Env()
	vars := make(door.SecretList, len(list))
	for i, kv := range list {
		vars[i] = door.Secret(kv)
	}
	return door.UserEnv{Vars: vars}, nil
}
