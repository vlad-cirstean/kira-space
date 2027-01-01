package environments

import (
	"context"
	"errors"
	"log/slog"
	"regexp"
	"strings"

	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// runVarName is a name a process can read as an environment variable.
var runVarName = regexp.MustCompile(`^[A-Za-z_][A-Za-z0-9_]*$`)

// reservedRunPrefix belongs to Kira's own run variables, which always win.
const reservedRunPrefix = "KIRA_"

// exportable reports whether a variable name may reach a run's process environment.
func exportable(name string) bool {
	return runVarName.MatchString(name) && !strings.HasPrefix(name, reservedRunPrefix)
}

// RunEnv is what a binding gives one run: the variables it exports, the names it skips and the
// bound environment's name, "" when the binding is off.
type RunEnv struct {
	Name    string
	Vars    []RunEnvVar
	Skipped []string
	// HasSecret says the bound environment holds a secret, exported or not.
	HasSecret bool
}

type RunEnvVar struct {
	Name   string
	Value  string
	Secret bool
}

// RunEnv resolves a run's binding to the variables it exports. shell is a normal script: it gets
// every exportable variable, secrets opened here and nowhere else. A smart run is an agent that
// reads its environment, so it gets plain values only. The collection layer never applies.
func (s *Service) RunEnv(binding string, shell bool) (RunEnv, error) {
	b, err := ParseBinding(binding)
	if err != nil {
		return RunEnv{}, ipcerr.BadRequest(err.Error())
	}
	list, err := s.deps.Env.ListEnvironments()
	if err != nil {
		return RunEnv{}, ipcerr.InternalErr(err)
	}
	active := ""
	for _, e := range list {
		if e.IsActive {
			active = e.ID
		}
	}
	id, err := s.Resolve(b, active)
	if err != nil {
		return RunEnv{}, err
	}
	if id == "" {
		return RunEnv{}, nil
	}
	out := RunEnv{}
	for _, e := range list {
		if e.ID == id {
			out.Name = e.Name
		}
	}
	vars, err := s.Effective("", id)
	if err != nil {
		return RunEnv{}, ipcerr.InternalErr(err)
	}
	src := s.deps.EnvSecrets.Snapshot()
	for _, v := range vars {
		out.HasSecret = out.HasSecret || v.IsSecret
		if !exportable(v.Name) || (v.IsSecret && !shell) {
			out.Skipped = append(out.Skipped, v.Name)
			continue
		}
		if !v.IsSecret {
			out.Vars = append(out.Vars, RunEnvVar{Name: v.Name, Value: v.Value})
			continue
		}
		val, err := runSecret(src, v.ref)
		if err != nil {
			return RunEnv{}, err
		}
		out.Vars = append(out.Vars, RunEnvVar{Name: v.Name, Value: val, Secret: true})
	}
	// Names and counts only, at Debug.
	slog.Debug("resolved environment variables for a run", "scope", "environments", "count", len(out.Vars), "skipped", len(out.Skipped))
	return out, nil
}

// runSecret opens one secret; an unset or unreadable one fails the run, never exporting nothing
// under the name.
func runSecret(src configfs.SecretSource, ref secretRef) (string, error) {
	v, err := src.Secret(context.Background(), "", ref.name)
	switch {
	case err == nil:
		return v, nil
	case errors.Is(err, configfs.ErrSecretMissing):
		return "", ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.apiFiles.secretUnset.body", map[string]string{"name": ref.name})
	}
	slog.Warn("an environment secret could not be read", "scope", "environments", "name", ref.name, "err", err)
	return "", ipcerr.T(ipcerr.CodeSecretStore, "backend.studio.apiFiles.secretUnreadable.body", map[string]string{"name": ref.name})
}
