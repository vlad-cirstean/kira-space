package layeringtest

import (
	"errors"
	"fmt"
	"go/types"
	"path"
	"path/filepath"
	"strings"

	"golang.org/x/tools/go/packages"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// uses finds what a block file uses that a mixed folder declares outside the block, and what a file
// outside the block uses that a block file declares: types, functions, methods and fields alike, so
// a use through a value counts as much as one by name. It type checks, so only the files of the
// host's build are seen.
func (c *checker) uses() error {
	root, err := filepath.Abs(c.Root)
	if err == nil {
		// The type checker reports real paths.
		root, err = fileservice.Host().Resolve(root)
	}
	if err != nil {
		return err
	}
	patterns := make([]string, len(c.Dirs))
	for i, dir := range c.Dirs {
		patterns[i] = "./" + path.Join(dir, "...")
	}
	pkgs, err := packages.Load(&packages.Config{
		Dir: root,
		Mode: packages.NeedName | packages.NeedFiles | packages.NeedImports | packages.NeedSyntax |
			packages.NeedTypes | packages.NeedTypesInfo,
	}, patterns...)
	if err != nil {
		return err
	}
	for _, p := range pkgs {
		if len(p.Errors) > 0 {
			problems := make([]error, len(p.Errors))
			for i, e := range p.Errors {
				problems[i] = e
			}
			return fmt.Errorf("type check %s: %w", p.PkgPath, errors.Join(problems...))
		}
		// file is p's position relative to the root, "" for one outside it or not checked.
		file := func(at string) string {
			rel, err := filepath.Rel(root, at)
			if err != nil || !filepath.IsLocal(rel) || strings.HasSuffix(rel, "_test.go") || c.Ignore(filepath.ToSlash(rel)) {
				return ""
			}
			return filepath.ToSlash(rel)
		}
		for id, obj := range p.TypesInfo.Uses {
			if !obj.Pos().IsValid() {
				continue
			}
			use := file(p.Fset.Position(id.Pos()).Filename)
			def := file(p.Fset.Position(obj.Pos()).Filename)
			if use == "" || def == "" || !c.crosses(use, def, obj) {
				continue
			}
			subject := path.Dir(use)
			if c.Mixed(subject) {
				subject = use
			}
			c.add(subject, def+"#"+obj.Name())
		}
	}
	return nil
}

// crosses reports that use may not name obj, declared in def.
func (c *checker) crosses(use, def string, obj types.Object) bool {
	if c.InBlock(use) {
		return !c.InBlock(def) && !c.shared(def) && c.Mixed(path.Dir(def))
	}
	dir := path.Dir(def)
	if c.BlockDir == nil || !c.InBlock(def) || c.composes(use, dir) {
		return false
	}
	switch obj.(type) {
	case *types.TypeName, *types.Const:
		return !c.names(use, dir)
	}
	return true
}
