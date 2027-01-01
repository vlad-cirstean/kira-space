package bridge

import (
	"context"
	"encoding/json"
	"errors"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// defaultExpensiveQueryRows stands in for the setting while it cannot be read.
const defaultExpensiveQueryRows = 100_000

// BlockSettings reads the settings. A failed read returns the error with the closed answers:
// results held for review, exec off and denied.
func BlockSettings(settings out.Settings) (door.Settings, error) {
	got, err := settings.Get(context.Background(), door.Empty{})
	if err == nil {
		return got, nil
	}
	slog.Warn("read settings, keeping the closed answers", "scope", "settings", "err", err)
	all := execcmd.ReviewClasses{Read: true, Write: true, Destructive: true}
	review := map[string]execcmd.ReviewClasses{}
	for _, e := range execcmd.Entries() {
		review[e.Binary] = all
	}
	raw, merr := json.Marshal(review)
	if merr != nil {
		return door.Settings{}, merr
	}
	return door.Settings{
		DbMcp:              door.DbMcpSettings{PreviewResponses: true, ExecUnknown: string(execcmd.Deny), ExecReview: raw},
		ExpensiveQueryRows: defaultExpensiveQueryRows,
	}, err
}

// AgentAPIGlobals reads the user's API settings an agent request inherits, per send.
func AgentAPIGlobals(settings out.Settings) func() (agentapi.Globals, error) {
	return func() (agentapi.Globals, error) {
		all, err := BlockSettings(settings)
		if err != nil {
			return agentapi.Globals{}, ipcerr.Plain(err)
		}
		return agentapi.Globals{HTTPVersion: all.Api.HTTPVersion, MaxResponseMb: all.Api.MaxResponseMb, MaxRedirects: all.Api.MaxRedirects}, nil
	}
}

// ExecRuleSet reads the user's exec rules and defaults, failing closed: unreadable settings or
// rules refuse every decision rather than fall back.
func ExecRuleSet(settings out.Settings) (execrules.Set, error) {
	all, err := BlockSettings(settings)
	if err != nil {
		return execrules.Set{}, errors.New("the exec settings could not be read")
	}
	if all.DbMcp.ExecRulesInvalid {
		return execrules.Set{}, errors.New("the exec rules in Kira Space's Studio MCP settings could not be read; ask the user to replace them")
	}
	return execrules.CompileJSON(all.DbMcp.ExecRules, all.DbMcp.ExecDefaults)
}

// AgentAPIAccess is the curl view of the exec rules, read per plan.
func AgentAPIAccess(settings out.Settings) func() (execrules.HTTPPolicy, error) {
	return func() (execrules.HTTPPolicy, error) {
		set, err := ExecRuleSet(settings)
		if err != nil {
			return execrules.HTTPPolicy{}, err
		}
		return set.HTTP(), nil
	}
}
