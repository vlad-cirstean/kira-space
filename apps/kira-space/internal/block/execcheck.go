package block

import (
	"context"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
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
	_, err := execrules.CompileJSON(s.ExecRules, s.ExecDefaults)
	return err
}
