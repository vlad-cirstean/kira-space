package adeflow

// Drop at v0.4.0: converts pre-v0.3.36 workflow YAML.

import (
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// ConvertWorkflows turns each <id>.yaml workflow without a same-stem playbook into <id>.md, once:
// the Marker file is written only when no file failed, so a failure retries on the next start. The
// YAML files and the step library stay on disk, unread afterwards.
func (r *Reader) ConvertWorkflows() error {
	if r.Marker == "" {
		return nil
	}
	if _, err := fileservice.Host().Stat(r.Marker); err == nil {
		return nil
	}
	ents, err := fileservice.Host().ReadDir(r.Dir)
	if err != nil && !os.IsNotExist(err) {
		return err
	}
	p := r.Playbooks()
	failed := 0
	for _, e := range ents {
		if e.Dir || !fileNamePattern.MatchString(e.Name) {
			continue
		}
		if err := r.convertOne(p, e.Name); err != nil {
			failed++
			slog.Warn("ade workflows: convert to playbook", "scope", "ade", "file", e.Name, "err", err)
		}
	}
	if failed > 0 {
		return fmt.Errorf("adeflow: %d workflow file(s) not converted", failed)
	}
	if err := fileservice.Host().MkdirAll(filepath.Dir(r.Marker)); err != nil {
		return err
	}
	return fileservice.Host().WriteFile(r.Marker, nil, 0o644)
}

func (r *Reader) convertOne(p *Playbooks, file string) error {
	stem := strings.TrimSuffix(file, ".yaml")
	if p.taken(stem) {
		return nil
	}
	src, err := fileservice.Host().ReadFile(filepath.Join(r.Dir, file))
	if err != nil {
		return err
	}
	wf, werr := ParseWith(src, r.Steps.lookup())
	if werr != nil {
		return errors.New(werr.Message)
	}
	p.wmu.Lock()
	defer p.wmu.Unlock()
	_, err = p.create(stem, string(WorkflowToPlaybook(wf)))
	return err
}
