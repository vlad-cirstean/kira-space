package main

import (
	"io"
	"maps"
	"slices"
	"strings"
	"testing"
)

const events = `{"Action":"pass","Package":"x/pkg","Test":"TestDone"}
{"Action":"fail","Package":"x/pkg","Test":"TestKnown"}
{"Action":"fail","Package":"x/pkg","Test":"TestNew"}
{"Action":"skip","Package":"x/pkg","Test":"TestSkipBoth"}
{"Action":"skip","Package":"x/pkg","Test":"TestSkipHere"}
{"Action":"fail","Package":"x/pkg","Test":"TestKnown/sub"}
{"Action":"fail","Package":"x/pkg"}
{"Action":"fail","Package":"x/dead"}
`

func TestEmptyFindsWhatProvedNothing(t *testing.T) {
	run, err := readEvents(strings.NewReader(events), io.Discard)
	if err != nil {
		t.Fatal(err)
	}
	declared := map[string]bool{"pkg.TestDone": true, "pkg.TestKnown": true, "pkg.TestLost": true}
	found := run.checkPasses(map[string]string{"pkg.TestKnown": "needs no backend"}, declared)
	want := map[string]string{
		"pkg.TestDone":  "passes against",
		"pkg.TestKnown": "does not pass",
		"pkg.TestLost":  "did not finish",
		"dead":          "no failing test",
	}
	if got := slices.Sorted(maps.Keys(found)); !slices.Equal(got, slices.Sorted(maps.Keys(want))) {
		t.Fatalf("findings for %v: %v", got, found)
	}
	for key, text := range want {
		if !strings.Contains(strings.Join(found[key], "\n"), text) {
			t.Errorf("%s: got %q, want %q", key, found[key], text)
		}
	}
}

func TestPendingFindsEveryMismatch(t *testing.T) {
	run, err := readEvents(strings.NewReader(events), io.Discard)
	if err != nil {
		t.Fatal(err)
	}
	listed := map[string]string{
		"pkg.TestDone":  "P1027 a window",
		"pkg.TestKnown": "P1027 a window",
		"pkg.TestGone":  "P1027 a window",
		"pkg.TestLater": "someday",
		"other.TestX":   "P1027 a window",
	}
	declared := map[string]bool{}
	for _, name := range []string{"Done", "Known", "New", "SkipBoth", "SkipHere", "Lost", "Later"} {
		declared["pkg.Test"+name] = true
	}
	found := run.checkPending(listed, declared, map[string]bool{"pkg.TestSkipBoth": true})
	want := map[string]string{
		"pkg.TestNew":      "fails and is not listed",
		"pkg.TestDone":     "but passes",
		"pkg.TestGone":     "no such test",
		"pkg.TestSkipHere": "not on the reference backend",
		"pkg.TestLater":    "names no phase",
		"pkg.TestLost":     "did not finish",
		"dead":             "no failing test",
	}
	if got := slices.Sorted(maps.Keys(found)); !slices.Equal(got, slices.Sorted(maps.Keys(want))) {
		t.Fatalf("findings for %v: %v", got, found)
	}
	for key, text := range want {
		if !strings.Contains(strings.Join(found[key], "\n"), text) {
			t.Errorf("%s: got %q, want %q", key, found[key], text)
		}
	}
}
