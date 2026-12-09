package scripts

import "regexp"

// The bindings of a run to the global environments; any other value is an environment id.
const (
	EnvOff    = "off"
	EnvActive = "active"
)

// BindingRE is a valid binding: off, active or an environment id (its file stem).
var BindingRE = regexp.MustCompile(`^(off|active|[a-z0-9][a-z0-9-]{0,63})$`)

// RunEnvVar is one environment variable a run reads. Secret rows carry the opened value for the
// run's env and masker; they never reach a preview, a command or a log.
type RunEnvVar struct {
	Name   string
	Value  string
	Secret bool
}

// RunEnv is what a binding gives one run: the variables it exports, names it skips and the
// environment's name for labels.
type RunEnv struct {
	// Name is the bound environment's name; "" when the binding is off.
	Name string
	Vars []RunEnvVar
	// Skipped lists variables not exported: a name not valid as an environment variable, one that
	// starts with KIRA_, or a secret of a smart run.
	Skipped []string
	// HasSecret says the bound environment holds a secret, exported or not.
	HasSecret bool
}

// EnvSource answers a binding for a run: shell is a normal script (secrets included), else a
// smart run (plain values only). A nil source reads no environment.
type EnvSource func(binding string, shell bool) (RunEnv, error)
