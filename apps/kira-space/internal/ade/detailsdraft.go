package ade

import (
	"slices"
	"strconv"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// draftTarget is one run branch of a step with several: its draft file slug and the label the
// joined handover and the UI show.
type draftTarget struct{ BranchID, Slug, Label string }

// draftTargets lists the draft targets of step stepID in task order; empty when the step runs on
// fewer than two branches (its draft keeps the plain path).
func (tc *taskCtx) draftTargets(stepID string) []draftTarget {
	if tc.wf == nil {
		return nil
	}
	steps := workflowSteps(*tc.wf)
	i := slices.IndexFunc(steps, func(d stepDef) bool { return d.ID == stepID })
	if i < 0 || steps[i].manual() {
		return nil
	}
	ids, err := tc.defTargets(steps[i])
	if err != nil || len(ids) < 2 {
		return nil
	}
	out := make([]draftTarget, 0, len(ids))
	for _, id := range ids {
		sb, ok := tc.branch(id)
		if !ok {
			return nil
		}
		nick := tc.nick[sb.CodeRepoID]
		slug := fileSlug(nick)
		if slices.ContainsFunc(ids, func(o string) bool {
			ob, ok := tc.branch(o)
			return ok && o != id && ob.CodeRepoID == sb.CodeRepoID
		}) {
			slug = fileSlug(nick + "-" + sb.Name)
		}
		base := slug
		for n := 2; slices.ContainsFunc(out, func(t draftTarget) bool { return t.Slug == slug }); n++ {
			slug = base + "-" + strconv.Itoa(n)
		}
		out = append(out, draftTarget{BranchID: id, Slug: slug, Label: nick + " · " + sb.Name})
	}
	return out
}

// draftTargetOf is the draft target of branchID in step stepID: its slug and branch id, both ""
// when the step has fewer than two targets or the branch is none of them.
func (tc *taskCtx) draftTargetOf(stepID, branchID string) draftTarget {
	for _, t := range tc.draftTargets(stepID) {
		if t.BranchID == branchID {
			return t
		}
	}
	return draftTarget{}
}

// draftSlugs are the valid draft slugs of step stepID, nil when it has fewer than two targets.
func (tc *taskCtx) draftSlugs(stepID string) []string {
	ts := tc.draftTargets(stepID)
	if len(ts) == 0 {
		return nil
	}
	out := make([]string, len(ts))
	for i, t := range ts {
		out[i] = t.Slug
	}
	return out
}

// draftLabels maps each target branch of step stepID to its label.
func (tc *taskCtx) draftLabels(stepID string) map[string]string {
	ts := tc.draftTargets(stepID)
	if len(ts) == 0 {
		return nil
	}
	out := make(map[string]string, len(ts))
	for _, t := range ts {
		out[t.BranchID] = t.Label
	}
	return out
}

// draftBranchOf maps a draft file's target slug of step stepID back to its branch id; "" for the
// plain draft or a slug no target has.
func (tc *taskCtx) draftBranchOf(stepID, slug string) string {
	for _, t := range tc.draftTargets(stepID) {
		if t.Slug == slug {
			return t.BranchID
		}
	}
	return ""
}

// joinStepDrafts is the one text of a stage's non-empty drafts.
func (tc *taskCtx) joinStepDrafts(stepID string, drafts []model.AdeHandover) string {
	labels := tc.draftLabels(stepID)
	return model.JoinDrafts(drafts, func(id string) string { return labels[id] })
}
