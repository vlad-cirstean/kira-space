package ade

import (
	"fmt"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Agent writes only, a proof folder as one entry, newest first, capped.
func TestFileSaves(t *testing.T) {
	row := func(rel, kind, by string, at int64) model.TaskFile {
		return model.TaskFile{RelPath: rel, Kind: kind, Review: model.TaskFileAccepted, AcceptedBy: by, AcceptedAt: at}
	}
	rows := []model.TaskFile{
		row("README.md", "readme", "step", 900),
		row("links.yaml", "links", "user", 900),
		row("notes/kira.md", "note", "kira", 900),
		row("notes/new.md", "note", "step", 0),
		{RelPath: "notes/bad.md", Kind: "note", Review: "invalid", AcceptedBy: "step", AcceptedAt: 900},
		row("proofs/a/proof.md", "proof", "step", 3000),
		row("proofs/a/shot.png", "proofimage", "orchestrator", 5000),
		row("handovers/draft-b.md", "draft", "orchestrator", 5000),
	}
	for i := range 12 {
		rows = append(rows, row(fmt.Sprintf("notes/n%02d.md", i), "note", "step", int64(1000+i)))
	}
	var got []string
	for _, s := range fileSaves(rows) {
		got = append(got, s.Path)
	}
	want := []string{"handovers/draft-b.md", "proofs/a/proof.md"}
	for i := 11; i > 3; i-- {
		want = append(want, fmt.Sprintf("notes/n%02d.md", i))
	}
	if !slices.Equal(got, want) {
		t.Fatalf("saves %v, want %v", got, want)
	}
}
