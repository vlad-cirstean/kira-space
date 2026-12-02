package cliprobe

import (
	"os"
	"testing"
)

func fakeStatFiles(files map[string]bool) func(string) (os.FileInfo, error) {
	return func(path string) (os.FileInfo, error) {
		if files[path] {
			return fakeExecutableFileInfo{}, nil
		}
		return nil, os.ErrNotExist
	}
}

type fakeExecutableFileInfo struct{ os.FileInfo }

func (fakeExecutableFileInfo) IsDir() bool       { return false }
func (fakeExecutableFileInfo) Mode() os.FileMode { return 0o755 }

func TestPathLocator(t *testing.T) {
	missing := func(string) (string, error) { return "", os.ErrNotExist }
	cases := []struct {
		name       string
		lookPath   func(string) (string, error)
		files      map[string]bool
		configured string
		want       string
		probed     int
	}{
		{"PATH wins", func(string) (string, error) { return "/usr/local/bin/gh", nil }, nil, "", "/usr/local/bin/gh", 1},
		{"Homebrew before /usr/local", missing, map[string]bool{"/opt/homebrew/bin/gh": true, "/usr/local/bin/gh": true}, "", "/opt/homebrew/bin/gh", 2},
		{"/usr/local fallback", missing, map[string]bool{"/usr/local/bin/gh": true}, "", "/usr/local/bin/gh", 3},
		{"miss lists every step", missing, nil, "", "", 3},
		{"configured first", missing, map[string]bool{"/x/gh": true, "/usr/local/bin/gh": true}, "/x/gh", "/x/gh", 1},
		{"configured miss falls through", missing, map[string]bool{"/usr/local/bin/gh": true}, "/x/gh", "/usr/local/bin/gh", 4},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			l := PathLocator{Name: "gh", Candidates: HomebrewPaths("gh"), LookPath: c.lookPath, Stat: fakeStatFiles(c.files)}
			path, probed, found := l.Locate(c.configured)
			if path != c.want || found != (c.want != "") || len(probed) != c.probed {
				t.Fatalf("Locate(%q) = (%q, %v, %v), want %q in %d probed", c.configured, path, probed, found, c.want, c.probed)
			}
		})
	}
}
