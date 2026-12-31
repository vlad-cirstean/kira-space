package ade

import (
	"fmt"
	"path/filepath"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// briefMaxBytes caps the brief; the step goal is its only long field and already holds 500
// characters.
const briefMaxBytes = 8 << 10

// briefSuffix ends a brief file's name; Recover sweeps the leftovers.
const briefSuffix = ".brief.md"

// writeBriefFile writes rec's brief for a provider that reads it from a file, returning "" and a
// no-op release for any other provider and for a session with no brief.
func (b *TaskBoard) writeBriefFile(agent harness.Provider, rec model.AdeSession, stem string) (path string, release func(), err error) {
	release = func() {}
	if !harness.TakesBriefFile(agent) || b.deps.AgentDir == "" {
		return "", release, nil
	}
	text := b.sessionBrief(rec)
	if text == "" {
		return "", release, nil
	}
	if err := fileservice.HostPrivate().MkdirAll(b.deps.AgentDir); err != nil {
		return "", release, fmt.Errorf("session brief: %w", err)
	}
	path = filepath.Join(b.deps.AgentDir, stem+briefSuffix)
	if err := fileservice.HostPrivate().WriteFile(path, []byte(text), 0o600); err != nil {
		return "", release, fmt.Errorf("session brief: %w", err)
	}
	return path, func() { _ = fileservice.Host().Remove(path) }, nil
}

// OnBrief is Tracker.OnBrief's target: what a new or cleared session of a task is told. "" for a
// session with no task folder.
func (b *TaskBoard) OnBrief(recordID string) string {
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil {
		return ""
	}
	return b.sessionBrief(*rec)
}

// sessionBrief renders the brief of rec, which need not be stored yet.
func (b *TaskBoard) sessionBrief(rec model.AdeSession) string {
	base, ok := b.reminderVars(rec)
	if !ok {
		return ""
	}
	tc, err := b.loadTaskCtx(rec.TaskID)
	if err != nil {
		return ""
	}
	v := llmprompts.BriefVars{
		Title: taskTitle(tc.task, tc.branches), Kind: base.Kind, Owner: base.Owner, Name: rec.Name, Cwd: rec.Cwd,
		Folder: base.Folder, Worktrees: base.Worktrees, Playbooks: base.Playbooks,
	}
	if sb, ok := tc.branch(rec.BranchID); ok && sb.Name != "" {
		v.Repo = llmprompts.RepoLineVars{Repo: b.repoNick(tc, sb), Branch: sb.Name, Worktree: rec.Cwd}
	}
	if view, err := b.timelineOf(rec.TaskID); err == nil {
		// A named agent owns the step its name spells and none else; the orchestrator the current one.
		step := view.current
		if rec.Name != "" {
			step = railStepNamed(view, rec.Name)
		}
		if step != "" {
			v.Step, v.Draft = step, filepath.Join(base.Folder, draftRel(step))
			for _, s := range view.steps {
				if s.Name == step {
					v.Goal = s.Goal
				}
			}
		}
	}
	if p := b.stateParentOf(tc.task); p != nil {
		v.ParentTitle, v.ParentFolder = p.Title, filepath.Join(base.Folder, p.Path)
	}
	return harness.TruncateTo(llmprompts.SpaceSessionBrief.Text(b.prompts(), v), briefMaxBytes)
}
