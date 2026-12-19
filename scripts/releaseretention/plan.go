package main

import (
	"errors"
	"fmt"
	"slices"

	"golang.org/x/mod/semver"

	"github.com/kirathecat/kira-studio/internal/releaseline"
)

const keepRecent = 5

type Decision struct {
	Tag     string
	Action  string   // keep, skip, delete
	Reasons []string // why kept or skipped
}

type Delete struct {
	ID     int64 // release id
	Tag    string
	Assets int   // asset count, for the log
	Size   int64 // summed asset bytes, for the log
}

// oldStepLine is the last line an updater before v0.4.2 can step into; those updaters target a
// line's first eligible release, so retention keeps it for lines up to here.
const oldStepLine = "v0.4"

// plan decides which releases to delete whole: published, non-prerelease releases with a plain
// vX.Y.Z tag. All else is skipped; errors leave nothing to delete.
func plan(rels []releaseline.Release, latest, asset string) ([]Decision, []Delete, error) {
	var decisions []Decision
	var cands []releaseline.Release
	seen := map[string]bool{}
	for _, r := range rels {
		switch {
		case seen[r.Tag]:
			decisions = append(decisions, Decision{r.Tag, "skip", []string{"duplicate"}})
			continue
		case r.Draft:
			decisions = append(decisions, Decision{r.Tag, "skip", []string{"draft"}})
		case r.Prerelease:
			decisions = append(decisions, Decision{r.Tag, "skip", []string{"prerelease"}})
		default:
			if _, ok := releaseline.Version(r.Tag); !ok {
				decisions = append(decisions, Decision{r.Tag, "skip", []string{"not a vX.Y.Z tag"}})
			} else {
				cands = append(cands, r)
			}
		}
		seen[r.Tag] = true
	}
	if len(cands) == 0 {
		return nil, nil, errors.New("no candidate releases")
	}
	slices.SortFunc(cands, func(a, b releaseline.Release) int { return semver.Compare(b.Tag, a.Tag) })
	if !slices.ContainsFunc(cands, func(r releaseline.Release) bool { return r.Tag == latest }) {
		return nil, nil, fmt.Errorf("latest release %q is not a candidate", latest)
	}

	reasons := map[string][]string{}
	add := func(tag, why string) { reasons[tag] = append(reasons[tag], why) }

	for _, l := range releaseline.Lines(cands, func(r releaseline.Release) bool { return releaseline.Eligible(r, asset) }) {
		if semver.Compare(l.Key, oldStepLine) <= 0 {
			add(l.Versions[0], "first of minor (pre-v0.4.2 updater)")
		}
		add(l.Versions[len(l.Versions)-1], "last patch of minor")
	}
	current := semver.MajorMinor(cands[0].Tag)
	n := 0
	for _, r := range cands {
		if semver.MajorMinor(r.Tag) == current && n < keepRecent {
			add(r.Tag, "current minor, last 5")
			n++
		}
	}
	add(latest, "releases/latest")

	var deletes []Delete
	for _, r := range cands {
		switch {
		case len(reasons[r.Tag]) > 0:
			decisions = append(decisions, Decision{r.Tag, "keep", reasons[r.Tag]})
		default:
			if r.ID <= 0 {
				return nil, nil, fmt.Errorf("release %s has no id", r.Tag)
			}
			var size int64
			for _, a := range r.Assets {
				size += a.Size
			}
			decisions = append(decisions, Decision{r.Tag, "delete", nil})
			deletes = append(deletes, Delete{ID: r.ID, Tag: r.Tag, Assets: len(r.Assets), Size: size})
		}
	}
	for _, d := range deletes {
		if d.Tag == latest {
			return nil, nil, fmt.Errorf("plan deletes the latest release %s", latest)
		}
	}
	return decisions, deletes, nil
}
