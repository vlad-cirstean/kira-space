package apifiles

import (
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/postman"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

type treeNode struct {
	item Item
	kids []int
}

// itemsOf nests the flat Postman item list, giving each item a file-unique key.
func itemsOf(tree *postman.Tree, stem string, s *Store) []Item {
	nodes := make([]treeNode, len(tree.Items))
	taken := map[string]bool{}
	var roots []int
	for i, src := range tree.Items {
		key := environments.FreeName(environments.Slug(src.Name, "item"), func(c string) bool { return taken[c] })
		taken[key] = true
		it := Item{ID: key, Name: src.Name}
		if src.Kind == postman.KindFolder {
			it.Items = &[]Item{}
		} else {
			req := src.Request
			if req.Method == "" {
				req = model.SavedRequest{Method: defaultMethod, BodyMode: bodyModeNone, CodeLanguage: langJSON}
			}
			h := HTTPOf(req)
			it.HTTP = &h
		}
		if js, err := encodeJSON(src.Origin); err == nil && len(src.Origin) > 0 {
			s.setOrigin(stem, key, js)
		}
		nodes[i].item = it
		if src.Parent == postman.RootParent {
			roots = append(roots, i)
		} else {
			nodes[src.Parent].kids = append(nodes[src.Parent].kids, i)
		}
	}
	var build func(idx []int) []Item
	build = func(idx []int) []Item {
		out := make([]Item, 0, len(idx))
		for _, i := range idx {
			n := nodes[i]
			if n.item.Items != nil {
				kids := build(n.kids)
				n.item.Items = &kids
			}
			out = append(out, n.item)
		}
		return out
	}
	return build(roots)
}

func (s *Store) dropOrigins(stem string) {
	for k := range s.origins {
		if strings.HasPrefix(k, stem+"\x00") {
			delete(s.origins, k)
		}
	}
}

// ImportCollection writes a parsed Postman collection as a collection file, returning its stem and
// keeping Postman origins for export.
func (s *Store) ImportCollection(tree *postman.Tree) (string, error) {
	s.mu.Lock()
	s.pend = &Changes{}
	stem, err := s.importCollectionLocked(tree)
	ch := *s.pend
	s.mu.Unlock()
	s.emit(ch)
	return stem, err
}

func (s *Store) importCollectionLocked(tree *postman.Tree) (string, error) {
	stem := s.freeStem(CollectionExt, environments.Slug(tree.Name, "collection"))
	saved, referenced, err := s.secretNames()
	if err != nil {
		return "", err
	}
	vars := environments.ImportVariables(stem, tree.Variables, environments.TakenSecrets(saved, referenced), nil)
	file := CollectionFile{Name: s.freeCollectionName(tree.Name), Environment: string(environments.BindingActive), Variables: vars, Items: itemsOf(tree, stem, s)}
	if js, err := encodeJSON(tree.Origin); err == nil {
		s.setOrigin(stem, "", js)
	}
	defer s.dropOrigins(stem)
	text, err := configfs.RenderYAML(file, "")
	if err != nil {
		return "", err
	}
	name := stem + CollectionExt
	if _, p := s.dec.collection(name, text); p != nil {
		return "", &InvalidError{Problem: p}
	}
	if _, err := s.collections.Save(name, "", text); err != nil {
		return "", err
	}
	return stem, nil
}

// freeCollectionName is name, or "name 2", "name 3" ... when taken, so a second import stays
// tellable from the first.
func (s *Store) freeCollectionName(name string) string {
	c := kiraschema.APICollections
	taken := func(n string) bool {
		sel := s.o.Dialect.Select(c.ID).From(c.Table)
		sel.Where(sel.Equal(c.Name, n))
		sel.Limit(1)
		var id string
		return sqlb.QueryRow(s.o.DB, sel).Scan(&id) == nil
	}
	if !taken(name) {
		return name
	}
	for n := 2; ; n++ {
		if cand := fmt.Sprintf("%s %d", name, n); !taken(cand) {
			return cand
		}
	}
}

func (s *Store) freeStem(ext, base string) string {
	return environments.FreeName(base, func(c string) bool { return fileExists(s.o.Dir, c+ext) })
}
