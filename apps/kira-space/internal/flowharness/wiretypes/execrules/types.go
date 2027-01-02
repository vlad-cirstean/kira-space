// Package execrules is the test copy of the wire types of apps/kira-space/internal/execrules.
package execrules

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execcmd"
)

type Rule struct {
	Action  execcmd.Action `json:"action"`
	Tool    string         `json:"tool"`
	Verbs   []string       `json:"verbs"`
	Targets []string       `json:"targets"`
	Effects []string       `json:"effects"`
}
