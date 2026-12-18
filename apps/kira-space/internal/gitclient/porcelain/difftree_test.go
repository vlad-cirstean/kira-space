package porcelain_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

func readFixtureRecords(t *testing.T, relPath string) [][]byte {
	t.Helper()
	b, err := os.ReadFile(filepath.Join("testdata", relPath))
	if err != nil {
		t.Fatalf("read fixture %s: %v (run KIRA_GIT_FIXTURES=write to regenerate the golden corpus)", relPath, err)
	}
	splitter := porcelain.NewRecordSplitter(0)
	recs, err := splitter.Push(b)
	if err != nil {
		t.Fatalf("split %s: %v", relPath, err)
	}
	if flushed := splitter.Flush(); flushed != nil {
		t.Fatalf("%s: unterminated trailing bytes: %q", relPath, flushed)
	}
	return recs
}

func strPtrEq(p *string, want string) bool { return p != nil && *p == want }

// TestParseNumstatRecords_RenameWithEdit proves probe framing: a rename's own record set
// is [counts+empty-path, originalPath, path].
func TestParseNumstatRecords_RenameWithEdit(t *testing.T) {
	t.Parallel()
	entries, err := porcelain.ParseNumstatRecords(readFixtureRecords(t, "diffTree/renameWithEdit.numstat.bin"))
	if err != nil {
		t.Fatalf("ParseNumstatRecords: %v", err)
	}
	if len(entries) != 1 {
		t.Fatalf("got %d entries, want 1", len(entries))
	}
	e := entries[0]
	if e.Path != "new.txt" || e.OriginalPath != "old.txt" {
		t.Fatalf("entry = %+v, want path=new.txt originalPath=old.txt", e)
	}
}

func TestParseNumstatRecords_Counts(t *testing.T) {
	t.Parallel()
	recs := [][]byte{
		[]byte("3\t0\ta.txt"),
		[]byte("-\t-\timg.png"),
		[]byte("2\t5\t"), []byte("old.txt"), []byte("new.txt"),
	}
	got, err := porcelain.ParseNumstatRecords(recs)
	if err != nil {
		t.Fatalf("ParseNumstatRecords: %v", err)
	}
	want := []porcelain.NumstatEntry{
		{Path: "a.txt", Added: 3},
		{Path: "img.png", Binary: true},
		{Path: "new.txt", OriginalPath: "old.txt", Added: 2, Deleted: 5},
	}
	if len(got) != len(want) {
		t.Fatalf("got %+v, want %+v", got, want)
	}
	for i := range want {
		if got[i] != want[i] {
			t.Fatalf("entry %d = %+v, want %+v", i, got[i], want[i])
		}
	}
}

func TestParseNameStatusRecords_RenameWithEdit(t *testing.T) {
	t.Parallel()
	entries, err := porcelain.ParseNameStatusRecords(readFixtureRecords(t, "diffTree/renameWithEdit.nameStatus.bin"))
	if err != nil {
		t.Fatalf("ParseNameStatusRecords: %v", err)
	}
	if len(entries) != 1 {
		t.Fatalf("got %d entries, want 1", len(entries))
	}
	e := entries[0]
	if e.Kind != porcelain.FileRenamed || e.Path != "new.txt" || !strPtrEq(e.OriginalPath, "old.txt") {
		t.Fatalf("entry = %+v, want renamed old.txt -> new.txt", e)
	}
	if e.Similarity == nil || *e.Similarity != 85 {
		t.Fatalf("similarity = %v, want 85", e.Similarity)
	}
}

func TestParseNameStatusRecords_Mixed(t *testing.T) {
	t.Parallel()
	nameStatus, err := porcelain.ParseNameStatusRecords(readFixtureRecords(t, "diffTree/mixed.nameStatus.bin"))
	if err != nil {
		t.Fatalf("ParseNameStatusRecords: %v", err)
	}

	byPath := make(map[string]porcelain.FileChange, len(nameStatus))
	for _, e := range nameStatus {
		byPath[e.Path] = e
	}
	want := map[string]porcelain.FileChangeKind{
		"added.txt":      porcelain.FileAdded,
		"bin.dat":        porcelain.FileModified,
		"copyDst.txt":    porcelain.FileCopied,
		"copySrc.txt":    porcelain.FileModified,
		"deleted.txt":    porcelain.FileDeleted,
		"modified.txt":   porcelain.FileModified,
		"typechange.txt": porcelain.FileTypeChanged,
	}
	for path, kind := range want {
		if byPath[path].Kind != kind {
			t.Fatalf("kind[%s] = %q, want %q", path, byPath[path].Kind, kind)
		}
	}
	cp := byPath["copyDst.txt"]
	if !strPtrEq(cp.OriginalPath, "copySrc.txt") {
		t.Fatalf("copyDst.txt = %+v, want copied from copySrc.txt", cp)
	}
	if cp.Similarity == nil || *cp.Similarity != 100 {
		t.Fatalf("copyDst.txt similarity = %v, want 100", cp.Similarity)
	}
	if byPath["added.txt"].Similarity != nil || byPath["added.txt"].OriginalPath != nil {
		t.Fatalf("added.txt = %+v, want no similarity/originalPath", byPath["added.txt"])
	}
}

// TestParseNumstatRecords_TruncatedRename proves an empty-path record with fewer than two
// following records is an error, not a panic.
func TestParseNumstatRecords_TruncatedRename(t *testing.T) {
	t.Parallel()
	records := [][]byte{[]byte("1\t1\t"), []byte("old.txt")} // missing the final "new.txt" record
	if _, err := porcelain.ParseNumstatRecords(records); err == nil {
		t.Fatal("expected an error for a record set ending mid-rename")
	}
}

func TestParseNameStatusRecords_UnknownLetter(t *testing.T) {
	t.Parallel()
	records := [][]byte{[]byte("Z"), []byte("some.txt")}
	if _, err := porcelain.ParseNameStatusRecords(records); err == nil {
		t.Fatal("expected an error for an unrecognised name-status letter")
	}
}

func TestParseNumstatRecords_PathStaysDecomposed(t *testing.T) {
	t.Parallel()
	decomposedE := string([]byte{0x65, 0xcc, 0x81}) // "e" + U+0301, decomposed "é"
	records := [][]byte{[]byte("1\t1\t" + "caf" + decomposedE + ".txt")}

	entries, err := porcelain.ParseNumstatRecords(records)
	if err != nil {
		t.Fatalf("ParseNumstatRecords: %v", err)
	}
	want := "caf" + decomposedE + ".txt"
	if len(entries) != 1 || entries[0].Path != want {
		t.Fatalf("entries = %+v, want Path %q byte-exact (untouched)", entries, want)
	}
}

func TestParseNameStatusRecords_PathStaysDecomposed(t *testing.T) {
	t.Parallel()
	decomposedE := string([]byte{0x65, 0xcc, 0x81}) // "e" + U+0301, decomposed "é"
	records := [][]byte{[]byte("M"), []byte("caf" + decomposedE + ".txt")}

	entries, err := porcelain.ParseNameStatusRecords(records)
	if err != nil {
		t.Fatalf("ParseNameStatusRecords: %v", err)
	}
	want := "caf" + decomposedE + ".txt"
	if len(entries) != 1 || entries[0].Path != want {
		t.Fatalf("entries = %+v, want Path %q byte-exact (untouched)", entries, want)
	}
}
