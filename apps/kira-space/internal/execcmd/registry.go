package execcmd

import (
	"fmt"
	"slices"
	"sort"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
)

// Action is what a rule or default does with a command.
type Action string

const (
	Allow Action = "allow"
	Ask   Action = "ask"
	Deny  Action = "deny"
)

// Valid reports whether a is allow, ask or deny.
func (a Action) Valid() bool { return a == Allow || a == Ask || a == Deny }

// AllEffects lists the effects in rank order.
var AllEffects = []Effect{Read, Write, Destructive}

// Levels is one action per effect.
type Levels struct {
	Read        Action `json:"read"`
	Write       Action `json:"write"`
	Destructive Action `json:"destructive"`
}

// For returns the action for effect e; an unknown effect denies.
func (l Levels) For(e Effect) Action {
	switch e {
	case Read:
		return l.Read
	case Write:
		return l.Write
	case Destructive:
		return l.Destructive
	}
	return Deny
}

// ReviewClasses says which effects hold their result for the user's review before the agent gets it.
type ReviewClasses struct {
	Read        bool `json:"read"`
	Write       bool `json:"write"`
	Destructive bool `json:"destructive"`
}

// For returns the setting for effect e; an unknown effect reviews.
func (r ReviewClasses) For(e Effect) bool {
	switch e {
	case Read:
		return r.Read
	case Write:
		return r.Write
	case Destructive:
		return r.Destructive
	}
	return true
}

// Valid reports whether all three actions are set to a known value.
func (l Levels) Valid() bool { return l.Read.Valid() && l.Write.Valid() && l.Destructive.Valid() }

// TargetKind is what a rule's targets name.
type TargetKind string

const (
	// TargetHost: curl hosts, apiaccess.HostRule entries.
	TargetHost TargetKind = "host"
	// TargetName: kubectl context names; * matches any run of characters.
	TargetName TargetKind = "name"
)

// Entry is one CLI exec supports.
type Entry struct {
	Renderer
	Label       string // shown in Settings
	Builtin     bool   // Kira performs the call itself (curl via agentapi): nothing to install or detect
	Setup       clisetup.Setup
	VersionArgs []string // argv after the binary that prints a version without credentials or server contact
	Target      TargetKind
	Verbs       []string // rule verb vocabulary; nil derives the distinct Renderer.Verbs names
	Defaults    Levels   // action per effect when no rule matches and Settings stores none
	// TargetLabel names the rule target in agent and deny text: "context", "Docker context", "repository", "host".
	TargetLabel string
	// PassEnv lists variables copied from Kira's environment when set; never a credential name.
	PassEnv []string
	// SetEnv is fixed KEY=VALUE hygiene appended last.
	SetEnv []string
	// Timeout is the spawn deadline; 0 takes the table's (caps.go).
	Timeout time.Duration
	// Follow matches a run that streams until stopped; it gets FollowTimeout instead of Timeout.
	Follow        func(argv []string) bool
	FollowTimeout time.Duration
}

// RuleVerbs is the verb vocabulary rules for this CLI name.
func (e Entry) RuleVerbs() []string {
	if e.Verbs != nil {
		return e.Verbs
	}
	var out []string
	for _, v := range e.Renderer.Verbs {
		for _, n := range v.Names {
			if !slices.Contains(out, n) {
				out = append(out, n)
			}
		}
	}
	return out
}

// Effects lists, in rank order, the effects this CLI's commands can have: those of its verb table, or all
// three when it has none (curl, whose effect follows the HTTP method).
func (e Entry) Effects() []Effect {
	if len(e.Renderer.Verbs) == 0 {
		return AllEffects
	}
	var out []Effect
	for _, ef := range AllEffects {
		if slices.ContainsFunc(e.Renderer.Verbs, func(v Verb) bool { return v.Effect == ef }) {
			out = append(out, ef)
		}
	}
	return out
}

var (
	regMu   sync.RWMutex
	entries = map[string]Entry{}
)

// Register adds a CLI from its binary file's init; a duplicate binary panics.
func Register(e Entry) {
	regMu.Lock()
	defer regMu.Unlock()
	if _, dup := entries[e.Binary]; dup {
		panic(fmt.Sprintf("execcmd: binary %q registered twice", e.Binary))
	}
	applyCap(&e)
	entries[e.Binary] = e
}

// Lookup returns the entry for binary.
func Lookup(binary string) (Entry, bool) {
	regMu.RLock()
	defer regMu.RUnlock()
	e, ok := entries[binary]
	return e, ok
}

// Entries returns every entry sorted by binary.
func Entries() []Entry {
	regMu.RLock()
	defer regMu.RUnlock()
	out := make([]Entry, 0, len(entries))
	for _, e := range entries {
		out = append(out, e)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Binary < out[j].Binary })
	return out
}
