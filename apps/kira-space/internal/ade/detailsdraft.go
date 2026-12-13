package ade

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// nickOf is the repo's nickname, else name, else its id: repoNickOf's rule.
func (tc *taskCtx) nickOf(codeRepoID string) string {
	return cmpNonEmpty(tc.nick[codeRepoID], codeRepoID)
}

// draftLabels labels every branch of the task "<repo> · <branch>" like TaskBoard.branchLabeler, so
// the Go and TS draft joins head a draft the same, whatever the step now resolves to.
func (tc *taskCtx) draftLabels() map[string]string {
	out := make(map[string]string, len(tc.branches))
	for _, br := range tc.branches {
		out[br.ID] = tc.nickOf(br.CodeRepoID) + " · " + br.Name
	}
	return out
}

// joinStepDrafts is the one text of a stage's non-empty drafts.
func (tc *taskCtx) joinStepDrafts(drafts []model.AdeHandover) string {
	labels := tc.draftLabels()
	return model.JoinDrafts(drafts, func(id string) string { return labels[id] })
}
