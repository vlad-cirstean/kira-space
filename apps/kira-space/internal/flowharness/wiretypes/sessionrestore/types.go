// Package sessionrestore is the test copy of the wire types of
// apps/kira-space/internal/sessionrestore.
package sessionrestore

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/docker"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
)

type State struct {
	Open    bool                     `json:"open"`
	Scripts []scriptruns.RestoreItem `json:"scripts"`
	Docker  docker.RestoreState      `json:"docker"`
	Agents  []ade.AgentItem          `json:"agents"`
}

type DockerChoice struct {
	EngineID string   `json:"engineId"`
	IDs      []string `json:"ids"`
}

type Args struct {
	Scripts []scriptruns.RestoreChoice `json:"scripts"`
	Docker  *DockerChoice              `json:"docker"`
	Agents  []ade.AgentChoice          `json:"agents"`
}

type AgentResult struct {
	ID     string          `json:"id"`
	Launch *adewire.Launch `json:"launch"`
	Code   string          `json:"code"`
	Error  string          `json:"error"`
}

type Result struct {
	Scripts []scriptruns.RestoreOutcome `json:"scripts"`
	Docker  *docker.RestoreResult       `json:"docker"`
	Agents  []AgentResult               `json:"agents"`
}
