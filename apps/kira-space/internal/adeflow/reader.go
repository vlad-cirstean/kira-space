package adeflow

import (
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
)

const WorkflowsFolder = "workflows"

// Reader lists the playbooks in the workflows folder.
type Reader struct {
	Dir string
	Now func() time.Time

	pbOnce sync.Once
	pb     *Playbooks
}

// Watch calls onChange when a playbook file changes.
func (r *Reader) Watch(onChange func()) (stop func(), err error) {
	return r.Playbooks().folder().Watch(onChange)
}

// List reads every playbook sorted by name; a missing directory is an empty list.
func (r *Reader) List() adewire.WorkflowsResult {
	return adewire.WorkflowsResult{Dir: r.Dir, Playbooks: r.Playbooks().List()}
}

func (r *Reader) WriteDocs() error { return r.Playbooks().folder().WriteDocs(DocModel()) }
