package configfs

import (
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

type memProjection struct{ m map[string]string }

func (p *memProjection) Snapshot() (map[string]string, error) { return p.m, nil }
func (p *memProjection) Record(file, js string, _ int64) error {
	p.m[file] = js
	return nil
}
func (p *memProjection) Forget(file string) error { delete(p.m, file); return nil }

func TestFolderEdit(t *testing.T) {
	decode := func(_ string, src []byte) (string, *Problem) {
		s := string(src)
		switch {
		case strings.Contains(s, "broken"):
			return "", &Problem{Line: 3, Message: "broken"}
		case strings.Contains(s, "reject"):
			return "", &Problem{Line: 1, Message: "rejected"}
		}
		return s, nil
	}
	setup := func(t *testing.T, text string) (*Folder[string], string) {
		dir := t.TempDir()
		f := &Folder[string]{Dir: dir, Ext: ".yaml", Decode: decode, Projection: &memProjection{m: map[string]string{}}}
		p := filepath.Join(dir, "a.yaml")
		if text != "" {
			if err := os.WriteFile(p, []byte(text), 0o644); err != nil {
				t.Fatal(err)
			}
		}
		return f, p
	}
	read := func(t *testing.T, p string) string {
		b, err := os.ReadFile(p)
		if err != nil {
			t.Fatal(err)
		}
		return string(b)
	}
	appendTo := func(add string) func([]byte) ([]byte, error) {
		return func(src []byte) ([]byte, error) { return append(src, add...), nil }
	}

	t.Run("saves the result", func(t *testing.T) {
		f, p := setup(t, "a\n")
		e, err := f.Edit("a.yaml", appendTo("b\n"), nil)
		if err != nil || e.Problem != nil || read(t, p) != "a\nb\n" {
			t.Fatalf("Edit = %+v, %v, file %q", e, err, read(t, p))
		}
	})
	t.Run("broken file refused with its entry", func(t *testing.T) {
		f, p := setup(t, "broken\n")
		e, err := f.Edit("a.yaml", appendTo("b\n"), nil)
		var be *BrokenError
		if !errors.As(err, &be) || be.Line != 3 || e.Problem == nil || read(t, p) != "broken\n" {
			t.Fatalf("Edit = %+v, %v, want BrokenError line 3 and the file untouched", e, err)
		}
	})
	t.Run("invalid result refused, file untouched", func(t *testing.T) {
		f, p := setup(t, "a\n")
		_, err := f.Edit("a.yaml", appendTo("reject\n"), nil)
		var ie *InvalidError
		if !errors.As(err, &ie) || ie.Problem.Message != "rejected" || read(t, p) != "a\n" {
			t.Fatalf("Edit err = %v, file %q, want InvalidError and the file untouched", err, read(t, p))
		}
	})
	t.Run("check overrides Decode", func(t *testing.T) {
		f, p := setup(t, "a\n")
		_, err := f.Edit("a.yaml", appendTo("b\n"), func(string, []byte) (string, *Problem) {
			return "", &Problem{Message: "custom"}
		})
		var ie *InvalidError
		if !errors.As(err, &ie) || ie.Problem.Message != "custom" || read(t, p) != "a\n" {
			t.Fatalf("Edit err = %v, want the custom check to refuse", err)
		}
	})
	t.Run("one conflict is retried", func(t *testing.T) {
		f, p := setup(t, "a\n")
		calls := 0
		e, err := f.Edit("a.yaml", func(src []byte) ([]byte, error) {
			calls++
			if calls == 1 {
				if _, err := fileservice.Host().Write(p, []byte("a\nx\n"), fileservice.WriteOptions{}); err != nil {
					t.Fatal(err)
				}
			}
			return append(src, "b\n"...), nil
		}, nil)
		if err != nil || e.Problem != nil || calls != 2 || read(t, p) != "a\nx\nb\n" {
			t.Fatalf("Edit = %v, calls %d, file %q, want a retry on the new text", err, calls, read(t, p))
		}
	})
	t.Run("two conflicts return ErrConflict", func(t *testing.T) {
		f, p := setup(t, "a\n")
		calls := 0
		_, err := f.Edit("a.yaml", func(src []byte) ([]byte, error) {
			calls++
			if _, err := fileservice.Host().Write(p, append(src, "x\n"...), fileservice.WriteOptions{}); err != nil {
				t.Fatal(err)
			}
			return append(src, "b\n"...), nil
		}, nil)
		if !errors.Is(err, ErrConflict) || calls != 2 {
			t.Fatalf("Edit err = %v, calls %d, want ErrConflict after one retry", err, calls)
		}
	})
	t.Run("missing file", func(t *testing.T) {
		f, _ := setup(t, "")
		if _, err := f.Edit("a.yaml", appendTo("b\n"), nil); !errors.Is(err, ErrNotFound) {
			t.Fatalf("Edit err = %v, want ErrNotFound", err)
		}
	})
}
