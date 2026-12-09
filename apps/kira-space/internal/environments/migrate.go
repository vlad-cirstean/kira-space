package environments

// drop at v0.4.0: the one-shot move of environments out of the api folder, for installs coming
// from v0.3.32.

import (
	"bytes"
	"database/sql"
	"errors"
	"fmt"
	"io/fs"
	"log/slog"
	"path/filepath"
	"regexp"
	"strings"

	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// MoveOptions locate what MoveFromAPI moves.
type MoveOptions struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
	// APIDir and EnvDir are <home>/config/api and <home>/config/environments.
	APIDir, EnvDir string
	// SyncDir is <home>/config/.sync.
	SyncDir string
}

const (
	apiCollectionExt = ".collection.yaml"
	syncSettings     = "sync.yaml"
	syncBase         = "base"
	apiModule        = "api"
)

var secretRefRe = regexp.MustCompile(`\$\{secret:([^}]+)\}`)

// MoveFromAPI moves every environment file out of the api folder into the environments folder with
// its secrets, binds the existing collections to the active environment and carries config sync's
// state over. Safe to rerun after a crash: copies skip identical bytes, secrets copy
// insert-or-ignore, collections change only without the key, originals go last.
func MoveFromAPI(o MoveOptions) error {
	host := fileservice.Host()
	entries, err := host.ReadDir(o.APIDir)
	if errors.Is(err, fs.ErrNotExist) {
		return nil
	}
	if err != nil {
		return fmt.Errorf("environments: list api folder: %w", err)
	}
	var originals []string
	for _, e := range entries {
		if !e.Dir && strings.HasSuffix(e.Name, FileExt) {
			originals = append(originals, e.Name)
		}
	}
	if len(originals) == 0 {
		return nil
	}

	copied := map[string]string{}
	referenced := map[string]bool{}
	for _, file := range originals {
		src, _, err := host.Read(filepath.Join(o.APIDir, file), configfs.MaxFileBytes)
		if err != nil {
			return fmt.Errorf("environments: read %s: %w", file, err)
		}
		target, err := copyEnvironmentFile(o, file, src)
		if err != nil {
			return err
		}
		copied[file] = target
		for _, m := range secretRefRe.FindAllSubmatch(src, -1) {
			referenced[string(m[1])] = true
		}
	}
	if err := copySecrets(o, referenced); err != nil {
		return err
	}
	if err := bindCollections(o); err != nil {
		return err
	}
	if err := moveSyncState(o, copied); err != nil {
		return err
	}
	for _, file := range originals {
		if err := host.Remove(filepath.Join(o.APIDir, file)); err != nil {
			return fmt.Errorf("environments: remove %s: %w", file, err)
		}
	}
	return pruneAPISecrets(o, referenced)
}

// copyEnvironmentFile writes src as an environment file under the first free stem and returns the
// file name; a file already holding the same bytes is the copy a crashed run made.
func copyEnvironmentFile(o MoveOptions, file string, src []byte) (string, error) {
	host := fileservice.Host()
	oldStem := strings.TrimSuffix(file, FileExt)
	taken := func(stem string) bool {
		got, _, err := host.Read(filepath.Join(o.EnvDir, stem+FileExt), configfs.MaxFileBytes)
		return err == nil && !bytes.Equal(got, src)
	}
	stem := FreeName(oldStem, taken)
	if stem != oldStem {
		slog.Warn("environments: an environment file name was taken, moved under another", "scope", "migrate", "from", file, "to", stem+FileExt)
	}
	if err := host.MkdirAll(o.EnvDir); err != nil {
		return "", fmt.Errorf("environments: create folder: %w", err)
	}
	if err := host.WriteFile(filepath.Join(o.EnvDir, stem+FileExt), src, 0o600); err != nil {
		return "", fmt.Errorf("environments: copy %s: %w", file, err)
	}
	if stem != oldStem {
		c := kiraschema.Environments
		ub := o.Dialect.Update(c.Table)
		ub.Set(ub.Assign(c.Stem, stem)).Where(ub.Equal(c.Stem, oldStem))
		if _, err := sqlb.Exec(o.DB, ub); err != nil {
			return "", fmt.Errorf("environments: rename stem %s: %w", oldStem, err)
		}
	}
	return stem + FileExt, nil
}

// copySecrets copies the sealed values of the named secrets from the api owner to the environments
// owner without opening them; a name already there stays.
func copySecrets(o MoveOptions, names map[string]bool) error {
	if len(names) == 0 {
		return nil
	}
	c := kiraschema.SecretValues
	sel := o.Dialect.Select(c.Name, c.Value, c.UpdatedMs).From(c.Table)
	sel.Where(sel.Equal(c.Scope, string(secrets.ScopeVariable)), sel.Equal(c.Owner, CollectionSecretOwner))
	rows, err := sqlb.Query(o.DB, sel)
	if err != nil {
		return fmt.Errorf("environments: read secrets: %w", err)
	}
	type sealed struct {
		name, value string
		at          int64
	}
	var found []sealed
	for rows.Next() {
		var s sealed
		if err := rows.Scan(&s.name, &s.value, &s.at); err != nil {
			rows.Close()
			return err
		}
		if names[s.name] {
			found = append(found, s)
		}
	}
	rows.Close()
	if err := rows.Err(); err != nil {
		return err
	}
	tx, err := o.DB.Begin()
	if err != nil {
		return fmt.Errorf("environments: begin: %w", err)
	}
	defer func() { _ = tx.Rollback() }()
	for _, s := range found {
		ib := o.Dialect.InsertInto(c.Table).Cols(c.Scope, c.Owner, c.Name, c.Value, c.UpdatedMs).
			Values(string(secrets.ScopeVariable), SecretOwner, s.name, s.value, s.at)
		sqlb.UpsertNothing(ib, []string{c.Scope, c.Owner, c.Name})
		if _, err := sqlb.Exec(tx, ib); err != nil {
			return fmt.Errorf("environments: copy secret: %w", err)
		}
	}
	return tx.Commit()
}

// bindCollections keeps what the active environment did for every collection: each collection file
// without an environment key reads the active environment.
func bindCollections(o MoveOptions) error {
	host := fileservice.Host()
	entries, err := host.ReadDir(o.APIDir)
	if err != nil {
		return fmt.Errorf("environments: list api folder: %w", err)
	}
	for _, e := range entries {
		if e.Dir || !strings.HasSuffix(e.Name, apiCollectionExt) {
			continue
		}
		path := filepath.Join(o.APIDir, e.Name)
		src, _, err := host.Read(path, configfs.MaxFileBytes)
		if err != nil {
			return fmt.Errorf("environments: read %s: %w", e.Name, err)
		}
		_, root, err := configfs.ParseMapping(src)
		if err != nil {
			// A broken collection file stays as it is; the api store reports it.
			slog.Warn("environments: a collection file was not bound", "scope", "migrate", "file", e.Name, "err", err)
			continue
		}
		if configfs.MapIndex(root, "environment") >= 0 {
			continue
		}
		out, err := configfs.EditYAML(src, []configfs.NodeSet{{Path: []string{"environment"}, Value: string(BindingActive)}})
		if err != nil {
			return fmt.Errorf("environments: bind %s: %w", e.Name, err)
		}
		if err := host.WriteFile(path, out, 0o600); err != nil {
			return fmt.Errorf("environments: write %s: %w", e.Name, err)
		}
	}
	return nil
}

// moveSyncState gives the environments module the api module's sync mode and deactivated files,
// and its base copies, so a shared environment keeps merging.
func moveSyncState(o MoveOptions, copied map[string]string) error {
	if err := moveSyncSettings(o, copied); err != nil {
		return err
	}
	host := fileservice.Host()
	for from, to := range copied {
		src := filepath.Join(o.SyncDir, syncBase, apiModule, from)
		dst := filepath.Join(o.SyncDir, syncBase, Folder, to)
		if _, err := host.Stat(src); err != nil {
			continue
		}
		if _, err := host.Stat(dst); err == nil {
			continue
		}
		if err := host.MkdirAll(filepath.Dir(dst)); err != nil {
			return fmt.Errorf("environments: create sync base folder: %w", err)
		}
		if err := host.Rename(src, dst, fileservice.RenameOptions{NoReplace: true}); err != nil {
			return fmt.Errorf("environments: move sync base of %s: %w", from, err)
		}
	}
	return nil
}

func moveSyncSettings(o MoveOptions, copied map[string]string) error {
	host := fileservice.Host()
	path := filepath.Join(o.SyncDir, syncSettings)
	src, _, err := host.Read(path, configfs.MaxFileBytes)
	if errors.Is(err, fs.ErrNotExist) {
		return nil
	}
	if err != nil {
		return fmt.Errorf("environments: read %s: %w", syncSettings, err)
	}
	var s struct {
		Modules     map[string]string   `yaml:"modules"`
		Deactivated map[string][]string `yaml:"deactivated"`
	}
	if err := yaml.Unmarshal(src, &s); err != nil {
		return fmt.Errorf("environments: parse %s: %w", syncSettings, err)
	}
	var sets []configfs.NodeSet
	if mode, ok := s.Modules[apiModule]; ok {
		if _, has := s.Modules[Folder]; !has {
			sets = append(sets, configfs.NodeSet{Path: []string{"modules", Folder}, Value: mode})
		}
	}
	var keep, moved []string
	for _, u := range s.Deactivated[apiModule] {
		if to, ok := copied[u]; ok {
			moved = append(moved, to)
		} else {
			keep = append(keep, u)
		}
	}
	if len(moved) > 0 {
		have := s.Deactivated[Folder]
		for _, u := range moved {
			if !contains(have, u) {
				have = append(have, u)
			}
		}
		sets = append(sets, configfs.NodeSet{Path: []string{"deactivated", Folder}, Value: have})
		if len(keep) == 0 {
			sets = append(sets, configfs.NodeSet{Path: []string{"deactivated", apiModule}, Unset: true})
		} else {
			sets = append(sets, configfs.NodeSet{Path: []string{"deactivated", apiModule}, Value: keep})
		}
	}
	if len(sets) == 0 {
		return nil
	}
	out, err := configfs.EditYAML(src, sets)
	if err != nil {
		return fmt.Errorf("environments: edit %s: %w", syncSettings, err)
	}
	return host.WriteFile(path, out, 0o644)
}

func contains(list []string, s string) bool {
	for _, x := range list {
		if x == s {
			return true
		}
	}
	return false
}

// pruneAPISecrets deletes the moved secrets no collection file still names from the api owner.
func pruneAPISecrets(o MoveOptions, moved map[string]bool) error {
	host := fileservice.Host()
	entries, err := host.ReadDir(o.APIDir)
	if err != nil {
		return fmt.Errorf("environments: list api folder: %w", err)
	}
	keep := map[string]bool{}
	for _, e := range entries {
		if e.Dir || !strings.HasSuffix(e.Name, apiCollectionExt) {
			continue
		}
		src, _, err := host.Read(filepath.Join(o.APIDir, e.Name), configfs.MaxFileBytes)
		if err != nil {
			return fmt.Errorf("environments: read %s: %w", e.Name, err)
		}
		for _, m := range secretRefRe.FindAllSubmatch(src, -1) {
			keep[string(m[1])] = true
		}
	}
	c := kiraschema.SecretValues
	for name := range moved {
		if keep[name] {
			continue
		}
		del := o.Dialect.DeleteFrom(c.Table)
		del.Where(del.Equal(c.Scope, string(secrets.ScopeVariable)), del.Equal(c.Owner, CollectionSecretOwner), del.Equal(c.Name, name))
		if _, err := sqlb.Exec(o.DB, del); err != nil {
			return fmt.Errorf("environments: drop api secret: %w", err)
		}
	}
	return nil
}
