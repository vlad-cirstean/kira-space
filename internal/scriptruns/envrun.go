package scriptruns

import (
	"errors"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/scripts"
)

// applyEnvironment adds the variables of the script's bound environment ahead of the params, so a
// Kira variable always wins. It returns the secret values for the masker. A binding that cannot
// resolve blocks the run: the run never starts with part of its environment.
func (s *Service) applyEnvironment(p *planned, pv *Preview) (secretVals []string) {
	b := p.script.Environment
	if s.Environment == nil || b == "" || b == scripts.EnvOff {
		return nil
	}
	env, err := s.Environment(b, p.script.Kind != scripts.KindSmart)
	if err != nil {
		setBlocker(pv, envMessage(err))
		return nil
	}
	pv.EnvSecret, pv.EnvSkipped = env.HasSecret, append(pv.EnvSkipped, env.Skipped...)
	for _, v := range env.Vars {
		pv.Env = append(pv.Env, EnvVar{Name: v.Name, Value: ifNot(v.Secret, v.Value), Secret: v.Secret, FromVar: EnvFromPrefix + env.Name})
		p.envList = append(p.envList, v.Name+"="+v.Value)
		if v.Secret {
			secretVals = append(secretVals, v.Value)
		}
	}
	return secretVals
}

// envMessage is the text of a failed binding, never a value.
func envMessage(err error) string {
	var ie *ipcerr.Error
	if errors.As(err, &ie) && ie.Message != "" {
		return ie.Message
	}
	return err.Error()
}
