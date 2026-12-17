package adeflow

// Drop at v0.4.0: converts pre-v0.3.36 workflow YAML.

import (
	"os"
	"path/filepath"
	"sync"

	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// StepLibrary resolves step references of old YAML workflows from <home>/config/steps while they
// are converted to playbooks. It is read only.
type StepLibrary struct {
	Dir string
}

func (l *StepLibrary) lookup() StepLookup {
	if l == nil {
		return nil
	}
	return l.Lookup
}

// Lookup is the StepLookup over current file text: a broken file is an error, so a workflow
// referencing it fails as a whole.
func (l *StepLibrary) Lookup(id string) (*yaml.Node, string) {
	if !fileNamePattern.MatchString(id + ".yaml") {
		return nil, "does not exist"
	}
	src, _, err := fileservice.Host().Read(filepath.Join(l.Dir, id+".yaml"), configfs.MaxFileBytes)
	if err != nil {
		if os.IsNotExist(err) {
			return nil, "does not exist"
		}
		return nil, "cannot be read"
	}
	step, node, werr := ParseStep(src)
	switch {
	case werr != nil:
		return nil, "is invalid: " + werr.Message
	case step.ID != id:
		return nil, "is invalid: id must equal the file name without .yaml"
	}
	return node, ""
}

type memProjection struct {
	mu sync.Mutex
	m  map[string]string
}

func (p *memProjection) Snapshot() (map[string]string, error) {
	p.mu.Lock()
	defer p.mu.Unlock()
	out := make(map[string]string, len(p.m))
	for k, v := range p.m {
		out[k] = v
	}
	return out, nil
}

func (p *memProjection) Record(file, js string, _ int64) error {
	p.mu.Lock()
	defer p.mu.Unlock()
	p.m[file] = js
	return nil
}

func (p *memProjection) Forget(file string) error {
	p.mu.Lock()
	defer p.mu.Unlock()
	delete(p.m, file)
	return nil
}
