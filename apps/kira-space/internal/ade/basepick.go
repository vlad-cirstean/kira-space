package ade

import (
	"context"
	"slices"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// baseCand is one branch a row may sit on.
type baseCand struct {
	name   string // "" is main
	behind int    // commits on the tip not reachable from the candidate
	ahead  int    // commits on the candidate not reachable from the tip
}

// pickBase is the closest candidate; a tie, or no candidate, keeps current. A candidate the tip
// holds nothing past is dropped unless it is current: a fresh child shares its parent's tip with
// the branch it came from, and a merged row sits at its base, so neither says which base is meant.
// Of equally close candidates only those the tip contains count, so a row rebased back onto main
// leaves a sibling branch it no longer contains.
func pickBase(current string, cands []baseCand) string {
	best, winners := -1, make([]baseCand, 0, len(cands))
	for _, c := range cands {
		if c.behind == 0 && c.name != current {
			continue
		}
		switch {
		case best < 0 || c.behind < best:
			best, winners = c.behind, append(winners[:0], c)
		case c.behind == best:
			winners = append(winners, c)
		}
	}
	if contained := slices.DeleteFunc(slices.Clone(winners), func(c baseCand) bool { return c.ahead != 0 }); len(contained) > 0 {
		winners = contained
	}
	names := make([]string, len(winners))
	for i, c := range winners {
		names[i] = c.name
	}
	switch {
	case slices.Contains(names, current):
		return current
	case len(names) == 1:
		return names[0]
	}
	return current
}

// baseCands lists what the row at me may sit on, with each one's distance: main, the current base
// and the task's other live rows of the repo, minus rows stacked on me (a base cannot sit on its
// own descendant).
func (b *TaskBoard) baseCands(ctx context.Context, entry *gitsession.RepoEntry, rec model.CodeRepo, tc *taskCtx, inv []porcelain.InventoryRef, me porcelain.InventoryRef, name, current string) []baseCand {
	caches, _ := b.cachesFor(rec.ID)
	byID := make(map[string]model.AdeTaskBranch, len(tc.branches))
	var self model.AdeTaskBranch
	for _, br := range tc.branches {
		byID[br.ID] = br
		if br.CodeRepoID == rec.ID && br.Name == name {
			self = br
		}
	}
	below := descendants(byID, self.ID)
	var cands []baseCand
	add := func(cand string, tip string) {
		if ahead, behind, err := aheadBehind(ctx, entry, caches, tip, me.Tip); err == nil {
			cands = append(cands, baseCand{name: cand, behind: behind, ahead: ahead})
		}
	}
	if _, mainTip, ok, err := entry.MainRefIn(ctx, inv); err == nil && ok {
		add("", mainTip)
	}
	remote, _ := entry.DefaultRemote(ctx)
	seen := map[string]bool{name: true}
	if current != "" {
		seen[current] = true
		if row, ok := resolveBaseRow(inv, current, remote); ok {
			add(current, row.Tip)
		}
	}
	for _, br := range tc.branches {
		if br.CodeRepoID != rec.ID || br.Name == "" || seen[br.Name] || br.ArchivedAt != nil || below[br.ID] {
			continue
		}
		seen[br.Name] = true
		if row, ok := localBranch(inv, br.Name); ok {
			add(br.Name, row.Tip)
		}
	}
	return cands
}
