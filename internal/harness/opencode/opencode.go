// Package opencode is the only package that knows the opencode CLI's flags, formats, config and
// tool names; facts.go holds unconfirmed facts.
package opencode

import (
	"os"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/opencode/hooks"
)

const ID = "opencode"

// defaultModel omits -m so the user's OpenCode model applies; ids depend on the user's logins,
// which a static catalog cannot list.
const defaultModel = "default"

// Catalog has no Efforts: the TUI takes -m but no effort flag; `--variant` is a flag of
// `opencode run` only (1.19.5, verified with --help).
var Catalog = harness.Catalog{Aliases: []string{defaultModel}, Default: defaultModel}

var (
	_ harness.Provider       = (*Provider)(nil)
	_ harness.Headless       = (*Provider)(nil)
	_ harness.HookHost       = (*Provider)(nil)
	_ harness.SessionLocator = (*Provider)(nil)
	_ harness.CostCapper     = (*Provider)(nil)
	_ harness.ModelLister    = (*Provider)(nil)
)

type Provider struct {
	// lookPath and stat are test seams for the CLI lookup; nil means exec.LookPath and os.Stat.
	lookPath func(string) (string, error)
	stat     func(string) (os.FileInfo, error)

	mcpList listCache
	models  modelCache
}

func New() *Provider { return &Provider{} }

func (*Provider) ID() string { return ID }

func (*Provider) Label() string { return "OpenCode" }

func (*Provider) Command() string { return "opencode" }

func (*Provider) ProductLabel() string { return "OpenCode" }

func (*Provider) HeadlessLabel() string { return "opencode run" }

func (*Provider) ModelLabel(alias string) string {
	if alias == defaultModel {
		return "OpenCode default model"
	}
	return alias
}

func (*Provider) Models() harness.Catalog { return Catalog }

// StageSettings: OpenCode takes none.
func (*Provider) StageSettings() []harness.StageSetting { return nil }

// CapsCost: OpenCode has no cost cap flag or config (U17).
func (*Provider) CapsCost() bool { return capsCost }

// StartHooks serves the listener the Kira plugin of a launched session reports into.
func (*Provider) StartHooks(o harness.HookOptions) (harness.HookListener, error) {
	srv, err := hooks.New(o)
	if err != nil {
		return nil, err
	}
	return srv, nil
}
