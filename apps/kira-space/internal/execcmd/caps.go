package execcmd

import (
	"errors"
	"fmt"
	"slices"
	"strings"
	"time"
)

// Stop causes: the run context's cancel cause says why a spawn ended early.
var (
	// ErrStopped is the owner pressing Stop on the op row.
	ErrStopped = errors.New("stopped by user")
	// ErrTimeCap is the run's time cap firing.
	ErrTimeCap = errors.New("time cap reached")
)

// DefaultTimeout caps a command no entry covers (an outside-subset run).
const DefaultTimeout = 30 * time.Minute

// GitTimeout caps an exec git run. Hooks run test suites; cap plus the 10 min approval wait stays
// under harness.MCPCallTimeout (35 min), else the agent CLI cuts the call and git dies.
const GitTimeout = 20 * time.Minute

// FollowTimeoutDefault caps a follow form (logs -f, --watch, port-forward).
const FollowTimeoutDefault = 30 * time.Minute

// timeCap is one binary's cap: Timeout for every run, FollowTimeout for those Follow matches.
type timeCap struct {
	Timeout       time.Duration
	FollowTimeout time.Duration
	Follow        func(argv []string) bool
}

// timeCaps is each binary's cap, copied by Register; git and curl have no follow forms.
var timeCaps = map[string]timeCap{
	"kubectl": {Timeout: 10 * time.Minute, FollowTimeout: FollowTimeoutDefault, Follow: kubectlFollow},
	"docker":  {Timeout: 10 * time.Minute, FollowTimeout: FollowTimeoutDefault, Follow: dockerFollow},
	"gh":      {Timeout: 2 * time.Minute, FollowTimeout: FollowTimeoutDefault, Follow: ghFollow},
	"git":     {Timeout: GitTimeout},
	"curl":    {Timeout: 5 * time.Minute},
}

func applyCap(e *Entry) {
	c, ok := timeCaps[e.Binary]
	if !ok {
		return
	}
	if e.Timeout == 0 {
		e.Timeout = c.Timeout
	}
	e.FollowTimeout, e.Follow = c.FollowTimeout, c.Follow
}

func hasTok(argv []string, toks ...string) bool {
	return slices.ContainsFunc(argv, func(a string) bool { return slices.Contains(toks, a) })
}

func kubectlFollow(argv []string) bool {
	switch {
	case hasTok(argv, "logs"):
		return hasTok(argv, "-f", "--follow")
	case hasTok(argv, "port-forward", "attach", "proxy"):
		return true
	case hasTok(argv, "exec"):
		return hasTok(argv, "-it", "-ti", "-i", "-t", "--stdin", "--tty")
	}
	return hasTok(argv, "-w", "--watch", "--watch-only")
}

func dockerFollow(argv []string) bool {
	switch {
	case hasTok(argv, "logs"):
		return hasTok(argv, "-f", "--follow")
	case hasTok(argv, "stats"):
		return !hasTok(argv, "--no-stream")
	}
	return hasTok(argv, "events", "attach")
}

func ghFollow(argv []string) bool {
	if hasTok(argv, "run") && hasTok(argv, "watch") {
		return true
	}
	return hasTok(argv, "checks") && hasTok(argv, "--watch")
}

// Cap is a run's time limit and the name of the rule that set it.
type Cap struct {
	Limit time.Duration
	// Name says what the limit covers: "kubectl", "kubectl follow form", "outside command".
	Name string
}

// String is the cap as the agent's stop text names it: "10m0s (time cap for kubectl)".
func (c Cap) String() string { return fmt.Sprintf("%s (time cap for %s)", c.Limit, c.Name) }

// CapFor returns a run's time cap: follow cap, else timeout, else DefaultTimeout, even for
// outside-subset runs.
func CapFor(argv []string) Cap {
	if len(argv) == 0 {
		return Cap{DefaultTimeout, "outside command"}
	}
	e, ok := Lookup(strings.TrimSpace(argv[0]))
	if !ok {
		return Cap{DefaultTimeout, "outside command"}
	}
	if e.Follow != nil && e.FollowTimeout > 0 && e.Follow(argv) {
		return Cap{e.FollowTimeout, e.Binary + " follow form"}
	}
	if e.Timeout > 0 {
		return Cap{e.Timeout, e.Binary}
	}
	return Cap{DefaultTimeout, e.Binary}
}

// CapsText lists every CLI's time cap, as "curl 5m, docker 10m; follow forms 30m; other 30m".
func CapsText() string {
	var parts []string
	var follow []string
	for _, e := range Entries() {
		if e.Timeout > 0 {
			parts = append(parts, e.Binary+" "+capMinutes(e.Timeout))
		}
		if e.Follow != nil && e.FollowTimeout > 0 {
			follow = append(follow, e.Binary)
		}
	}
	text := strings.Join(parts, ", ")
	if len(follow) > 0 {
		text += fmt.Sprintf("; follow forms (%s) %s", strings.Join(follow, ", "), capMinutes(FollowTimeoutDefault))
	}
	return text + "; other " + capMinutes(DefaultTimeout)
}

func capMinutes(d time.Duration) string { return fmt.Sprintf("%dm", int(d.Minutes())) }
