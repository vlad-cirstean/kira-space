package appwire

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/scripts"
)

// runEnv asks the block what a binding gives one run.
func (w *Wired) runEnv(binding string, shell bool) (scripts.RunEnv, error) {
	env, err := w.blockIn.Environments.RunEnv(context.Background(), door.EnvBinding{Binding: binding, Shell: shell})
	if err != nil {
		return scripts.RunEnv{}, err
	}
	var vars []scripts.RunEnvVar
	for _, v := range env.Vars {
		vars = append(vars, scripts.RunEnvVar{Name: v.Name, Value: string(v.Value), Secret: v.Secret})
	}
	return scripts.RunEnv{Name: env.Name, Vars: vars, Skipped: env.Skipped, HasSecret: env.HasSecret}, nil
}
