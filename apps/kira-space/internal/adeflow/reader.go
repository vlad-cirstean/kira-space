package adeflow

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

const WorkflowsFolder = "workflows"

// Reader lists and resolves workflows over a configfs.Folder; only the writer methods create the
// directory or write a workflow file.
type Reader struct {
	Dir string
	// Store persists the last valid workflow per file, so a file broken on disk keeps its previous
	// version across restarts.
	Store configfs.Projection
	Now   func() time.Time
	Steps *StepLibrary
	// Journal is the file a rename records its plan in so a crash can finish it (RecoverRename);
	// empty disables journaling.
	Journal string

	wmu  sync.Mutex // serializes the writer methods
	once sync.Once
	f    *configfs.Folder[adewire.Workflow]

	pbOnce sync.Once
	pb     *Playbooks

	gmu  sync.Mutex // guards gets
	gets map[string]getMemo
}

type getMemo struct {
	tok getToken
	wf  adewire.Workflow
}

// getToken identifies the inputs of a Get: the workflow file and the step library it resolves
// against.
type getToken struct {
	wfMtime, wfSize       int64
	stepsMtime, stepsSize int64
	stepsFiles            int
}

func (r *Reader) folder() *configfs.Folder[adewire.Workflow] {
	r.once.Do(func() {
		r.f = &configfs.Folder[adewire.Workflow]{
			Dir:        r.Dir,
			Ext:        ".yaml",
			Name:       fileNamePattern,
			Decode:     r.decode,
			Projection: r.Store,
			Now:        r.Now,
		}
	})
	return r.f
}

func (r *Reader) lookup() StepLookup { return r.Steps.lookup() }

func (r *Reader) decode(file string, src []byte) (adewire.Workflow, *configfs.Problem) {
	return decodeWorkflow(file, src, r.lookup())
}

func decodeWorkflow(file string, src []byte, lookup StepLookup) (adewire.Workflow, *configfs.Problem) {
	wf, werr := ParseWith(src, lookup)
	if werr == nil && wf.ID != strings.TrimSuffix(file, ".yaml") {
		werr = &adewire.WorkflowError{Message: i18n.T("backend.space.ade.workflowIdMismatch.body", nil)}
	}
	if werr != nil {
		return adewire.Workflow{}, &configfs.Problem{Line: werr.Line, Message: werr.Message}
	}
	return wf, nil
}

func toEntry(e configfs.Entry[adewire.Workflow]) adewire.WorkflowEntry {
	out := adewire.WorkflowEntry{FileName: e.File, Path: e.Path, Hash: e.Hash, Workflow: e.Value}
	if e.Problem != nil {
		out.Error = &adewire.WorkflowError{Line: e.Problem.Line, Message: e.Problem.Message}
	}
	return out
}

// Watch calls onChange when a workflow or playbook file changes.
func (r *Reader) Watch(onChange func()) (stop func(), err error) {
	stopWf, err := r.folder().Watch(onChange)
	if err != nil {
		return nil, err
	}
	stopPb, err := r.Playbooks().folder().Watch(onChange)
	if err != nil {
		stopWf()
		return nil, err
	}
	return func() { stopWf(); stopPb() }, nil
}

// List reads every *.yaml file and every playbook, each sorted by name; usedBy counts live tasks
// per workflow id; a missing directory is an empty list.
func (r *Reader) List(usedBy func(id string) int) adewire.WorkflowsResult {
	out := adewire.WorkflowsResult{Dir: r.Dir, Workflows: make([]adewire.WorkflowEntry, 0), Playbooks: r.Playbooks().List()}
	for _, e := range r.folder().List() {
		entry := toEntry(e)
		if entry.Workflow != nil && usedBy != nil {
			entry.UsedBy = usedBy(entry.Workflow.ID)
		}
		out.Workflows = append(out.Workflows, entry)
	}
	return out
}

// Get returns the workflow with id: the file's current version when valid, else the last valid one;
// only <id>.yaml is read.
func (r *Reader) Get(id string) (adewire.Workflow, bool) {
	if id == "" {
		return adewire.Workflow{}, false
	}
	tok, tokOK := r.getToken(id)
	if tokOK {
		r.gmu.Lock()
		m, hit := r.gets[id]
		r.gmu.Unlock()
		if hit && m.tok == tok {
			return cloneWorkflow(m.wf), true
		}
	}
	if e, ok := r.folder().Get(id + ".yaml"); ok && e.Value != nil && e.Value.ID == id {
		// Only a file that parses now is memoised: a broken file answers with its last good version
		// and must keep re-reading.
		if tokOK && e.Problem == nil {
			r.gmu.Lock()
			if r.gets == nil {
				r.gets = map[string]getMemo{}
			}
			r.gets[id] = getMemo{tok: tok, wf: *e.Value}
			r.gmu.Unlock()
			return cloneWorkflow(*e.Value), true
		}
		return *e.Value, true
	}
	return adewire.Workflow{}, false
}

// cloneWorkflow lets a caller reorder or replace steps without touching the memo; nested maps and
// slices stay shared.
func cloneWorkflow(wf adewire.Workflow) adewire.Workflow {
	wf.Steps = slices.Clone(wf.Steps)
	return wf
}

// getToken stats the workflow file and lists the step library once; ok is false when the file is
// unreadable.
func (r *Reader) getToken(id string) (getToken, bool) {
	fi, err := fileservice.Host().Stat(filepath.Join(r.Dir, id+".yaml"))
	if err != nil {
		return getToken{}, false
	}
	tok := getToken{wfMtime: fi.ModTime.UnixNano(), wfSize: fi.Size}
	if r.Steps == nil || r.Steps.Dir == "" {
		return tok, true
	}
	ents, err := fileservice.Host().ReadDir(r.Steps.Dir)
	if err != nil {
		return tok, os.IsNotExist(err)
	}
	for _, e := range ents {
		if e.Dir {
			continue
		}
		tok.stepsFiles++
		tok.stepsSize += e.Size
		tok.stepsMtime = max(tok.stepsMtime, e.ModTime.UnixNano())
	}
	return tok, true
}

func (r *Reader) WriteDocs() error { return r.folder().WriteDocs(DocModel()) }

func (r *Reader) Validate(src string) adewire.WorkflowValidation {
	wf, werr := ParseWith([]byte(src), r.lookup())
	if werr != nil {
		return adewire.WorkflowValidation{Error: werr}
	}
	return adewire.WorkflowValidation{Workflow: &wf}
}
