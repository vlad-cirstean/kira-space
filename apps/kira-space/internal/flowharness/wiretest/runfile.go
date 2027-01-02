package wiretest

import wirescripts "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"

// A run file as a user writes it: snake_case YAML, a field at its default left out.

const runFileHeader = "Kira run. Options: AGENTS.md in this folder."

type runFile struct {
	Name        string       `json:"name"`
	Kind        string       `json:"kind,omitempty"`
	Command     string       `json:"command,omitempty"`
	Prompt      string       `json:"prompt,omitempty"`
	Collection  string       `json:"collection,omitempty"`
	Color       string       `json:"color,omitempty"`
	Dir         string       `json:"dir,omitempty"`
	Path        string       `json:"path,omitempty"`
	UseAdeDir   bool         `json:"use_ade_dir,omitempty"`
	Environment string       `json:"environment,omitempty"`
	Params      []runParam   `json:"params,omitempty"`
	Smart       *runSmart    `json:"smart,omitempty"`
	Schedule    *runSchedule `json:"schedule,omitempty"`
	MCP         *runMCP      `json:"mcp,omitempty"`
}

type runParam struct {
	Name     string   `json:"name"`
	Type     string   `json:"type"`
	Options  []string `json:"options,omitempty"`
	Default  []string `json:"default,omitempty"`
	Required bool     `json:"required,omitempty"`
	Secret   bool     `json:"secret,omitempty"`
}

type runSmart struct {
	Model        string      `json:"model,omitempty"`
	MaxBudgetUSD float64     `json:"max_budget_usd,omitempty"`
	NoCostCap    bool        `json:"no_cost_cap,omitempty"`
	Timeout      string      `json:"timeout,omitempty"`
	Tools        []string    `json:"tools,omitzero"`
	BashPatterns []string    `json:"bash_patterns,omitempty"`
	MCP          []runChoice `json:"mcp,omitempty"`
}

type runChoice struct {
	Server   string   `json:"server"`
	AllTools bool     `json:"all_tools,omitempty"`
	Tools    []string `json:"tools,omitempty"`
}

type runSchedule struct {
	Cron     string              `json:"cron"`
	Timezone string              `json:"timezone,omitempty"`
	Enabled  bool                `json:"enabled"`
	Confirm  bool                `json:"confirm"`
	Timeout  string              `json:"timeout,omitempty"`
	Params   map[string][]string `json:"params,omitempty"`
}

type runMCP struct {
	Enabled     bool   `json:"enabled,omitempty"`
	Description string `json:"description,omitempty"`
	Run         string `json:"run,omitempty"`
	Mode        string `json:"mode,omitempty"`
	Timeout     string `json:"timeout,omitempty"`
}

func runFileOf(f wirescripts.CustomScriptFields) runFile {
	out := runFile{Name: f.Name, Kind: f.Kind, Collection: f.Collection, Dir: f.DirMode, Path: f.WorkingDir, UseAdeDir: f.UseAdeDir}
	if f.Environment != wirescripts.EnvOff {
		out.Environment = f.Environment
	}
	if f.Color != "none" {
		out.Color = f.Color
	}
	if f.Kind == wirescripts.KindSmart {
		out.Prompt = f.Command
	} else {
		out.Command = f.Command
	}
	for _, p := range f.Params {
		out.Params = append(out.Params, runParam(p))
	}
	if s := f.Smart; s != nil {
		smart := &runSmart{
			Model: s.Model, MaxBudgetUSD: s.MaxBudgetUSD, NoCostCap: s.NoCostCap, Timeout: s.Timeout,
			Tools: s.Tools, BashPatterns: s.BashPatterns,
		}
		for _, m := range s.MCP {
			smart.MCP = append(smart.MCP, runChoice(m))
		}
		out.Smart = smart
	}
	if s := f.Schedule; s != nil {
		out.Schedule = &runSchedule{
			Cron: s.Cron, Timezone: s.Timezone, Enabled: s.Enabled, Confirm: s.Confirm, Timeout: s.Timeout, Params: s.Params,
		}
	}
	if m := f.MCP; m != nil {
		access := runMCP{Enabled: m.Enabled, Description: m.Description, Run: m.Run, Mode: m.Mode, Timeout: m.Timeout}
		if access.Run == wirescripts.MCPRunPrompt {
			access.Run = ""
		}
		if access.Mode == wirescripts.MCPModeShort {
			access.Mode = ""
		}
		if access != (runMCP{}) {
			out.MCP = &access
		}
	}
	return out
}
