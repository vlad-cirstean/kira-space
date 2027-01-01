package block

import (
	"context"
	"encoding/json"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
)

// ExecCheck judges stored exec settings; it needs no built block.
type ExecCheck struct{}

func (ExecCheck) Check(_ context.Context, s door.ExecSettings) (door.ExecVerdict, error) {
	if err := checkExec(s); err != nil {
		return door.ExecVerdict{Error: err.Error()}, nil
	}
	return door.ExecVerdict{}, nil
}

func checkExec(s door.ExecSettings) error {
	if s.ExecUnknown != "" && !execrules.ValidUnknown(s.ExecUnknown) {
		return fmt.Errorf("invalid value %q", s.ExecUnknown)
	}
	var rules []execrules.Rule
	var defaults map[string]execcmd.Levels
	if len(s.ExecRules) > 0 {
		if err := json.Unmarshal(s.ExecRules, &rules); err != nil {
			return err
		}
	}
	if len(s.ExecDefaults) > 0 {
		if err := json.Unmarshal(s.ExecDefaults, &defaults); err != nil {
			return err
		}
	}
	_, err := execrules.Compile(rules, defaults)
	return err
}
