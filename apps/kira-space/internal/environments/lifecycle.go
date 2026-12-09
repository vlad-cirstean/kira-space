package environments

import (
	"database/sql"
	"errors"
	"fmt"
	"maps"
	"os"
	"path/filepath"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/postman"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/palette"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"go.yaml.in/yaml/v3"
)

const copySuffix = " copy"

// ErrInvalidOrder marks a reorder with no ids, an unknown id or a repeated id.
var ErrInvalidOrder = errors.New("environments: the order is not valid")

func notFound(what string) error { return ipcerr.NotFoundNamed(what) }

func normalColor(c string) string { return palette.Normalize(OrDefault(c, "none")) }

// createFile writes a new file under a free stem and returns the stem.
func (s *Store) createFile(base string, render func(stem string) ([]byte, error)) (string, error) {
	s.mu.Lock()
	s.pend = &Changes{}
	stem := s.freeStem(base)
	var err error
	if text, rerr := render(stem); rerr != nil {
		err = rerr
	} else if _, serr := s.folder.Save(stem+FileExt, "", text); serr != nil {
		err = serr
	}
	ch := *s.pend
	s.mu.Unlock()
	s.emit(ch)
	if err != nil {
		return "", err
	}
	return stem, nil
}

// Create writes a new environment file named after f.Name and returns the row id.
func (s *Store) Create(f File) (string, error) {
	stem, err := s.createFile(Slug(f.Name, "environment"), func(string) ([]byte, error) {
		return configfs.RenderYAML(f, "")
	})
	if err != nil {
		return "", err
	}
	return s.rowID(stem)
}

// Delete removes the environment's file.
func (s *Store) Delete(id string) error {
	file, err := s.fileOf(id)
	if err != nil {
		return err
	}
	s.mu.Lock()
	s.pend = &Changes{}
	var rerr error
	if err := fileservice.Host().Remove(filepath.Join(s.o.Dir, file)); err != nil && !os.IsNotExist(err) {
		rerr = fmt.Errorf("environments: remove %s: %w", file, err)
	}
	s.syncLocked()
	ch := *s.pend
	s.mu.Unlock()
	s.emit(ch)
	return rerr
}

// Reorder puts the listed environments first, in order, the rest after in their relative order;
// order is app state in sort_order, not the files.
func (s *Store) Reorder(ids []string) error {
	if len(ids) == 0 {
		return fmt.Errorf("%w: no ids", ErrInvalidOrder)
	}
	s.mu.Lock()
	s.pend = &Changes{}
	err := s.tx(func(tx *sql.Tx, ch *Changes) error {
		c := kiraschema.Environments
		d := s.o.Dialect
		set := sqlb.SortSet{Table: c.Table, Key: c.ID, Order: c.SortOrder, Select: d.Select(c.ID).From(c.Table).OrderBy(c.SortOrder, c.Name, c.Stem)}
		if err := sqlb.ReorderSortOrder(tx, d, set, ids); err != nil {
			return fmt.Errorf("%w: %v", ErrInvalidOrder, err)
		}
		ch.List = true
		return nil
	})
	ch := *s.pend
	s.mu.Unlock()
	if err != nil {
		return err
	}
	s.emit(ch)
	return nil
}

// Duplicate copies the file as "<name> copy", returns the new row id and copies each secret so the
// original's is untouched. Sealed values move as ciphertext of the same scope only through Reveal
// and Put: the copy decrypts in this process.
func (s *Store) Duplicate(id string) (string, error) {
	file, err := s.fileOf(id)
	if err != nil {
		return "", err
	}
	if e, ok := s.folder.Get(file); !ok {
		return "", fmt.Errorf("%w: %s", ErrNotFound, file)
	} else if e.Problem != nil {
		return "", &BrokenError{File: file, Line: e.Problem.Line}
	}
	src, _, err := s.folder.Read(file)
	if err != nil {
		return "", err
	}
	doc, root, err := configfs.ParseMapping(src)
	if err != nil {
		return "", err
	}
	name := ""
	if i := configfs.MapIndex(root, "name"); i >= 0 {
		name = root.Content[i].Value
	}
	name += copySuffix
	SetScalar(root, "name", name)
	var copied []string
	stem, err := s.createFile(Slug(name, "environment"), func(stem string) ([]byte, error) {
		return s.duplicateSecrets(doc, root, stem, &copied)
	})
	if err != nil {
		for _, n := range copied {
			_ = s.o.Secrets.Delete(n)
		}
		return "", err
	}
	return s.rowID(stem)
}

// duplicateSecrets seals each secret variable of the copy under stem with the original's value,
// appends to copied and returns the document.
func (s *Store) duplicateSecrets(doc, root *yaml.Node, stem string, copied *[]string) ([]byte, error) {
	names, referenced, err := s.secretNames()
	if err != nil {
		return nil, err
	}
	taken := map[string]bool{}
	saved := map[string]bool{}
	for _, n := range names {
		taken[n], saved[n] = true, true
	}
	for n := range referenced {
		taken[n] = true
	}
	seq := variablesSeq(root, false)
	if seq == nil {
		return configfs.EncodeYAML(doc)
	}
	for _, v := range seq.Content {
		if v.Kind != yaml.MappingNode {
			continue
		}
		old := SecretNameOf(scalarOf(v, "secret"))
		if old == "" {
			continue
		}
		fresh := FreeName(SecretName(stem, scalarOf(v, "name")), func(c string) bool { return taken[c] })
		taken[fresh] = true
		if saved[old] {
			val, err := s.o.Secrets.Reveal(old)
			if err != nil {
				return nil, err
			}
			if err := s.o.Secrets.Put(fresh, val); err != nil {
				return nil, fmt.Errorf("environments: copy secret: %w", err)
			}
			*copied = append(*copied, fresh)
		}
		if err := setValue(v, "secret", "${secret:"+fresh+"}"); err != nil {
			return nil, err
		}
	}
	return configfs.EncodeYAML(doc)
}

// TakenSecrets is the set of secret names an import must not reuse: saved and referenced ones.
func TakenSecrets(saved []string, referenced map[string]bool) map[string]bool {
	taken := maps.Clone(referenced)
	if taken == nil {
		taken = map[string]bool{}
	}
	for _, n := range saved {
		taken[n] = true
	}
	return taken
}

// ImportVariables converts imported variables to file variables, a repeated name keeping the first;
// put receives each secret's value under the name its file will reference. A secret name never
// repeats one in taken (saved or referenced names, which an import must not overwrite).
func ImportVariables(stem string, vars []postman.Variable, taken map[string]bool, put func(name, value string)) []Variable {
	var out []Variable
	seen := map[string]bool{}
	secretNames := maps.Clone(taken)
	if secretNames == nil {
		secretNames = map[string]bool{}
	}
	for _, v := range vars {
		if v.Name == "" || seen[v.Name] {
			continue
		}
		seen[v.Name] = true
		if !v.Secret {
			out = append(out, Variable{Name: v.Name, Value: v.Value, Description: v.Description})
			continue
		}
		name := FreeName(SecretName(stem, v.Name), func(c string) bool { return secretNames[c] })
		secretNames[name] = true
		if put != nil && v.Value != "" {
			put(name, v.Value)
		}
		out = append(out, Variable{Name: v.Name, Secret: "${secret:" + name + "}", Description: v.Description})
	}
	return out
}

// ImportPostman writes a Postman environment as a file, sealing secrets first so a failing store
// leaves nothing; returns the file stem.
func (s *Store) ImportPostman(env *postman.Environment) (string, error) {
	s.mu.Lock()
	s.pend = &Changes{}
	stem, err := s.importLocked(env)
	ch := *s.pend
	s.mu.Unlock()
	s.emit(ch)
	return stem, err
}

func (s *Store) importLocked(env *postman.Environment) (string, error) {
	stem := s.freeStem(Slug(env.Name, "environment"))
	puts := map[string]string{}
	names, referenced, err := s.secretNames()
	if err != nil {
		return "", err
	}
	vars := ImportVariables(stem, env.Variables, TakenSecrets(names, referenced), func(name, value string) { puts[name] = value })
	if len(puts) > 0 && !s.o.Secrets.Status().Available {
		return "", ErrSecretStoreOff
	}
	var written []string
	cleanup := func() {
		for _, n := range written {
			_ = s.o.Secrets.Delete(n)
		}
	}
	for name, value := range puts {
		if err := s.o.Secrets.Put(name, value); err != nil {
			cleanup()
			return "", fmt.Errorf("environments: seal secret: %w", err)
		}
		written = append(written, name)
	}
	text, err := configfs.RenderYAML(File{Name: env.Name, Variables: vars}, "")
	if err == nil {
		name := stem + FileExt
		if _, p := s.dec.file(name, text); p != nil {
			err = &InvalidError{Problem: p}
		} else {
			_, err = s.folder.Save(name, "", text)
		}
	}
	if err != nil {
		cleanup()
		return "", err
	}
	return stem, nil
}
