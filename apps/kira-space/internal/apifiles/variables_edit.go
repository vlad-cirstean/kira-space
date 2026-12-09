package apifiles

import (
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/internal/configfs"
)

// variableFiles is the variable edit engine's view of the collection files.
type variableFiles struct{ s *Store }

// PlanVariableEdits validates edits to collection files; nothing is written. Every edit's scope is
// environments.KindCollection; nil for no edits.
func (s *Store) PlanVariableEdits(edits []environments.VariableEdit) (*environments.VariablePlan, error) {
	return environments.PlanEdits(variableFiles{s}, edits)
}

func (variableFiles) Kind() string { return environments.KindCollection }
func (variableFiles) Ext() string  { return CollectionExt }

func (v variableFiles) Locked(fn func() error) error {
	s := v.s
	s.mu.Lock()
	s.pend = &Changes{}
	err := fn()
	ch := *s.pend
	s.mu.Unlock()
	s.emit(ch)
	return err
}

func (v variableFiles) FileOf(ownerID string) (string, error) { return v.s.collectionFile(ownerID) }

func (v variableFiles) Check(file string) error {
	s := v.s
	e, ok := s.collections.Get(file)
	switch {
	case !ok:
		return fmt.Errorf("%w: %s", ErrNotFound, file)
	case e.Problem != nil:
		s.noteProblems1(file, collectionSig(e))
		return &BrokenError{File: file, Line: e.Problem.Line}
	}
	return s.skippedBroken(file)
}

func (v variableFiles) Read(file string) ([]byte, string, error) { return v.s.collections.Read(file) }

func (v variableFiles) Decode(file string, out []byte) *configfs.Problem {
	_, p := v.s.dec.collection(file, out)
	return p
}

func (v variableFiles) Save(file, baseHash, text string) (string, error) {
	d, err := v.s.saveLocked(kindCollection, file, baseHash, text)
	if err != nil {
		return "", err
	}
	return d.Hash, nil
}

func (v variableFiles) Secrets() *environments.Secrets { return v.s.o.Secrets }

func (v variableFiles) SecretNames() ([]string, map[string]bool, error) { return v.s.secretNames() }

func (v variableFiles) Changed(key environments.OwnerKey) {
	v.s.pend.variables(key.ID)
	v.s.pend.Config = true
}

// UnsetSecrets names the secret variables of a file whose value is not saved.
func (s *Store) UnsetSecrets(file string) ([]string, error) {
	if _, err := kindOf(file); err != nil {
		return nil, err
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	e, ok := s.collections.Get(file)
	if !ok || e.Value == nil {
		return nil, fmt.Errorf("%w: %s", ErrNotFound, file)
	}
	saved, err := s.o.Secrets.Names()
	if err != nil {
		return nil, err
	}
	set := map[string]bool{}
	for _, n := range saved {
		set[n] = true
	}
	out := []string{}
	for _, v := range e.Value.Variables {
		if v.Secret != "" && !set[environments.SecretNameOf(v.Secret)] {
			out = append(out, v.Name)
		}
	}
	return out, nil
}
