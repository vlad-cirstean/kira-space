// Package gittree reads the files of a git revision without a checkout.
package gittree

import (
	"archive/tar"
	"bytes"
	"errors"
	"io"
	"io/fs"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/toolout"
)

// Each calls fn for every regular file of rev below paths, all files without paths. Names are
// slash separated and relative to the repository at root.
func Each(root, rev string, fn func(name string, mode fs.FileMode, data []byte) error, paths ...string) error {
	args := []string{"archive", rev}
	if len(paths) > 0 {
		args = append(append(args, "--"), paths...)
	}
	out, err := toolout.Read(root, nil, "git", args...)
	if err != nil {
		return err
	}
	for r := tar.NewReader(bytes.NewReader(out)); ; {
		h, err := r.Next()
		if errors.Is(err, io.EOF) {
			return nil
		}
		if err != nil {
			return err
		}
		if h.Typeflag != tar.TypeReg || strings.Contains(h.Name, "..") {
			continue
		}
		b, err := io.ReadAll(r)
		if err != nil {
			return err
		}
		if err := fn(h.Name, h.FileInfo().Mode().Perm(), b); err != nil {
			return err
		}
	}
}
