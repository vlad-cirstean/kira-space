package environments

import (
	"database/sql"
	"errors"
	"fmt"
	"log/slog"
	"path/filepath"
	"sort"
	"sync"

	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// Folder is the module folder name under <home>/config.
const Folder = "environments"

// Options builds a Store.
type Options struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
	// Dir is the environments folder, <home>/config/environments.
	Dir     string
	Secrets *Secrets
	// OnChange receives what a load or write made stale, outside the store's lock.
	OnChange func(Changes)
}

// Changes lists what a load or a write made stale in the renderer's caches.
type Changes struct {
	// List is set when the environment list changed.
	List bool
	// Config is set when a file's problem set changed.
	Config bool
	// Variables holds the ids of environments whose variable rows changed.
	Variables map[string]struct{}
}

// Empty reports whether nothing changed.
func (c Changes) Empty() bool { return !c.List && !c.Config && len(c.Variables) == 0 }

func (c *Changes) variables(id string) {
	if c.Variables == nil {
		c.Variables = map[string]struct{}{}
	}
	c.Variables[id] = struct{}{}
}

func (c *Changes) merge(o Changes) {
	c.List = c.List || o.List
	c.Config = c.Config || o.Config
	for id := range o.Variables {
		c.variables(id)
	}
}

// Store keeps the environments tables in step with the files, one way.
type Store struct {
	o      Options
	dec    decoders
	folder *configfs.Folder[File]

	mu       sync.Mutex // serializes loads and writes, and guards the fields below
	pend     *Changes
	problems map[string]string
	stop     func()
}

// New builds the store; it creates nothing on disk.
func New(o Options) (*Store, error) {
	dec, err := newDecoders()
	if err != nil {
		return nil, err
	}
	s := &Store{o: o, dec: dec, pend: &Changes{}, problems: map[string]string{}}
	s.folder = &configfs.Folder[File]{
		Dir: o.Dir, Ext: FileExt, Name: nameRe, Decode: dec.file,
		Projection: &projection{s: s},
	}
	return s, nil
}

// Dir is the environments folder.
func (s *Store) Dir() string { return s.o.Dir }

// Start loads the folder, writes AGENTS.md and watches it; docs or watch failure is logged, never
// fatal.
func (s *Store) Start() {
	s.Sync()
	model, err := DocModel()
	if err == nil {
		err = s.folder.WriteDocs(model)
	}
	if err != nil {
		slog.Warn("environments: write AGENTS.md", "scope", "startup", "err", err)
	}
	stop, err := configfs.WatchDir(s.o.Dir, ".yaml", s.Sync)
	if err != nil {
		slog.Warn("environments: watch folder", "scope", "startup", "err", err)
		return
	}
	s.mu.Lock()
	s.stop = stop
	s.mu.Unlock()
}

// Close stops the watch.
func (s *Store) Close() {
	s.mu.Lock()
	stop := s.stop
	s.stop = nil
	s.mu.Unlock()
	if stop != nil {
		stop()
	}
}

// Sync reloads the folder and reports what changed.
func (s *Store) Sync() {
	s.mu.Lock()
	s.pend = &Changes{}
	s.syncLocked()
	ch := *s.pend
	s.mu.Unlock()
	s.emit(ch)
}

func (s *Store) emit(ch Changes) {
	if !ch.Empty() && s.o.OnChange != nil {
		s.o.OnChange(ch)
	}
}

func (s *Store) syncLocked() []configfs.Entry[File] {
	entries := s.folder.List()
	s.noteProblems(entries)
	if err := s.pruneOrphans(entries); err != nil {
		slog.Warn("environments: prune rows without a file", "scope", "config", "err", err)
	}
	return entries
}

// pruneOrphans drops projected rows whose file is gone, then closes the order gap.
func (s *Store) pruneOrphans(entries []configfs.Entry[File]) error {
	present := map[string]bool{}
	for _, e := range entries {
		if stem, ok := StemOf(e.File, FileExt); ok {
			present[stem] = true
		}
	}
	return s.tx(func(tx *sql.Tx, ch *Changes) error {
		c := kiraschema.Environments
		sel := s.o.Dialect.Select(c.ID, c.Stem).From(c.Table)
		sel.Where(sel.IsNotNull(c.Stem))
		rows, err := sqlb.Query(tx, sel)
		if err != nil {
			return err
		}
		var gone []string
		for rows.Next() {
			var id, stem string
			if err := rows.Scan(&id, &stem); err != nil {
				_ = rows.Close()
				return err
			}
			if !present[stem] {
				gone = append(gone, id)
			}
		}
		if err := rows.Err(); err != nil {
			_ = rows.Close()
			return err
		}
		_ = rows.Close()
		for _, id := range gone {
			del := s.o.Dialect.DeleteFrom(c.Table)
			del.Where(del.Equal(c.ID, id))
			if _, err := sqlb.Exec(tx, del); err != nil {
				return err
			}
			ch.List = true
			ch.variables(id)
		}
		if len(gone) > 0 {
			return s.reindex(tx)
		}
		return nil
	})
}

func (s *Store) reindex(tx *sql.Tx) error {
	c := kiraschema.Environments
	d := s.o.Dialect
	return sqlb.ReindexSortOrder(tx, d, sqlb.SortSet{
		Table: c.Table, Key: c.ID, Order: c.SortOrder,
		Select: d.Select(c.ID).From(c.Table).OrderBy(c.SortOrder, c.Name, c.Stem),
	})
}

// problemSig is a problem's identity for change detection.
func problemSig(p *configfs.Problem) string {
	if p == nil {
		return ""
	}
	return fmt.Sprintf("%d:%s", p.Line, p.Message)
}

// noteProblems records file problems, flagging a Config change when the set differs.
func (s *Store) noteProblems(entries []configfs.Entry[File]) {
	next := map[string]string{}
	for _, e := range entries {
		if sig := problemSig(e.Problem); sig != "" {
			next[e.File] = sig
		}
	}
	if len(next) != len(s.problems) {
		s.pend.Config = true
	} else {
		for k, v := range next {
			if s.problems[k] != v {
				s.pend.Config = true
				break
			}
		}
	}
	s.problems = next
}

// noteProblem records one file's problem signature after a write.
func (s *Store) noteProblem(file, sig string) {
	if s.problems[file] != sig {
		s.pend.Config = true
	}
	if sig == "" {
		delete(s.problems, file)
		return
	}
	s.problems[file] = sig
}

// FileView is one environment file's state.
type FileView struct {
	File     string                `json:"file"`
	Kind     string                `json:"kind"`
	Path     string                `json:"path"`
	Name     string                `json:"name"`
	Problem  *configfs.ViewProblem `json:"problem"`
	LastGood bool                  `json:"lastGood"`
}

// SecretView is one secret name: saved, referenced, or both.
type SecretView struct {
	Name       string `json:"name"`
	Set        bool   `json:"set"`
	Referenced bool   `json:"referenced"`
}

// View is everything the environment config panels show.
type View struct {
	Dir     string         `json:"dir"`
	Files   []FileView     `json:"files"`
	Secrets []SecretView   `json:"secrets"`
	Storage secrets.Status `json:"storage"`
}

// View loads the folder and reports its files and secret names.
func (s *Store) View() (View, error) {
	s.mu.Lock()
	s.pend = &Changes{}
	entries := s.syncLocked()
	ch := *s.pend
	s.mu.Unlock()
	s.emit(ch)

	v := View{Dir: s.o.Dir, Files: []FileView{}, Secrets: []SecretView{}}
	for _, e := range entries {
		fv := FileView{File: e.File, Kind: KindEnvironment, Path: e.Path, LastGood: e.Problem != nil && e.Value != nil}
		if e.Value != nil {
			fv.Name = e.Value.Name
		}
		fv.Problem = configfs.ProblemView(e.Problem)
		v.Files = append(v.Files, fv)
	}
	saved, referenced, err := s.secretNames()
	if err != nil {
		return View{}, err
	}
	set := map[string]bool{}
	all := map[string]bool{}
	for _, n := range saved {
		set[n], all[n] = true, true
	}
	for n := range referenced {
		all[n] = true
	}
	sorted := make([]string, 0, len(all))
	for n := range all {
		sorted = append(sorted, n)
	}
	sort.Strings(sorted)
	for _, n := range sorted {
		v.Secrets = append(v.Secrets, SecretView{Name: n, Set: set[n], Referenced: referenced[n]})
	}
	v.Storage = s.o.Secrets.Status()
	return v, nil
}

func (s *Store) secretNames() (saved []string, referenced map[string]bool, err error) {
	saved, err = s.o.Secrets.Names()
	if err != nil {
		return nil, nil, fmt.Errorf("environments: list saved secrets: %w", err)
	}
	c := kiraschema.EnvironmentVariables
	sel := s.o.Dialect.Select(c.SecretRef).Distinct().From(c.Table)
	sel.Where(sel.Equal(c.IsSecret, 1), sel.IsNotNull(c.SecretRef))
	rows, err := sqlb.Query(s.o.DB, sel)
	if err != nil {
		return nil, nil, fmt.Errorf("environments: list referenced secrets: %w", err)
	}
	defer rows.Close()
	referenced = map[string]bool{}
	for rows.Next() {
		var n string
		if err := rows.Scan(&n); err != nil {
			return nil, nil, err
		}
		referenced[n] = true
	}
	return saved, referenced, rows.Err()
}

// ---- reads ----

// Ref is an environment as its file last read, its last good value, so a mid-edit invalid file
// never changes what agents may use.
type Ref struct {
	ID          string
	Name        string
	Description string
	Color       string
	File        File
}

// List reads every environment file that has a valid value, in file order.
func (s *Store) List() ([]Ref, error) {
	s.mu.Lock()
	s.pend = &Changes{}
	entries := s.folder.List()
	ch := *s.pend
	s.mu.Unlock()
	s.emit(ch)

	out := make([]Ref, 0, len(entries))
	for _, e := range entries {
		if e.Value == nil {
			continue
		}
		stem, ok := StemOf(e.File, FileExt)
		if !ok {
			continue
		}
		id, err := s.idByStem(stem)
		if errors.Is(err, sql.ErrNoRows) {
			continue
		}
		if err != nil {
			return nil, fmt.Errorf("environments: read environment %s: %w", stem, err)
		}
		out = append(out, Ref{ID: id, Name: e.Value.Name, Description: e.Value.Description, Color: normalColor(e.Value.Color), File: *e.Value})
	}
	return out, nil
}

// ByID is one environment's last good file; an unknown id is a not-found error.
func (s *Store) ByID(id string) (Ref, error) {
	list, err := s.List()
	if err != nil {
		return Ref{}, err
	}
	for _, e := range list {
		if e.ID == id {
			return e, nil
		}
	}
	return Ref{}, notFound("environment")
}

func (s *Store) idByStem(stem string) (string, error) {
	c := kiraschema.Environments
	sel := s.o.Dialect.Select(c.ID).From(c.Table)
	sel.Where(sel.Equal(c.Stem, stem))
	var id string
	err := sqlb.QueryRow(s.o.DB, sel).Scan(&id)
	return id, err
}

func (s *Store) rowID(stem string) (string, error) {
	id, err := s.idByStem(stem)
	if err != nil {
		return "", fmt.Errorf("environments: the written row is missing: %w", err)
	}
	return id, nil
}

// Write errors, matched with errors.Is or errors.As.
var ErrNotFound = errors.New("environments: not found")

// BrokenError and InvalidError are the folder's refusals; errors.As matches either name.
type (
	BrokenError  = configfs.BrokenError
	InvalidError = configfs.InvalidError
)

func fileExists(dir, name string) bool {
	_, err := fileservice.Host().Stat(filepath.Join(dir, name))
	return err == nil
}

func (s *Store) freeStem(base string) string {
	return FreeName(base, func(c string) bool { return fileExists(s.o.Dir, c+FileExt) })
}

func (s *Store) fileOf(id string) (string, error) {
	var stem sql.NullString
	c := kiraschema.Environments
	sel := s.o.Dialect.Select(c.Stem).From(c.Table)
	sel.Where(sel.Equal(c.ID, id))
	err := sqlb.QueryRow(s.o.DB, sel).Scan(&stem)
	if errors.Is(err, sql.ErrNoRows) || err == nil && !stem.Valid {
		return "", fmt.Errorf("%w: environment %s", ErrNotFound, id)
	}
	if err != nil {
		return "", fmt.Errorf("environments: locate environment %s: %w", id, err)
	}
	return stem.String + FileExt, nil
}

// PutSecret seals value as the secret name.
func (s *Store) PutSecret(name, value string) error { return s.o.Secrets.Put(name, value) }

// DeleteSecret removes the secret name.
func (s *Store) DeleteSecret(name string) error { return s.o.Secrets.Delete(name) }

// SecretsView is the namespace's secret names, for a combined panel.
func (s *Store) SecretsView() ([]SecretView, error) {
	v, err := s.View()
	if err != nil {
		return nil, err
	}
	return v.Secrets, nil
}

// ---- file text ----

// FileDetail is one environment file as the editor dialog shows it: raw text and base hash.
type FileDetail struct {
	configfs.FileView
	Kind string `json:"kind"`
}

// FileText answers one file's text and state.
func (s *Store) FileText(file string) (FileDetail, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.detailLocked(file)
}

func (s *Store) detailLocked(file string) (FileDetail, error) {
	fv, ok := s.folder.View(file)
	if !ok {
		return FileDetail{}, fmt.Errorf("%w: %s", ErrNotFound, file)
	}
	return FileDetail{FileView: fv, Kind: KindEnvironment}, nil
}

// SaveFile writes text as the file's content, valid or not; a stale baseHash gives
// configfs.ErrConflict.
func (s *Store) SaveFile(file, baseHash, text string) (FileDetail, error) {
	s.mu.Lock()
	s.pend = &Changes{}
	d, err := s.saveLocked(file, baseHash, text)
	ch := *s.pend
	s.mu.Unlock()
	s.emit(ch)
	return d, err
}

func (s *Store) saveLocked(file, baseHash, text string) (FileDetail, error) {
	if _, ok := s.folder.Get(file); !ok {
		return FileDetail{}, fmt.Errorf("%w: %s", ErrNotFound, file)
	}
	e, err := s.folder.Save(file, baseHash, []byte(text))
	if err != nil {
		return FileDetail{}, err
	}
	s.noteProblem(file, problemSig(e.Problem))
	return s.detailLocked(file)
}

// Form applies the form's edits to the draft text as YAML node edits and decodes it; nothing is
// written.
func (s *Store) Form(file, text string, edits []configfs.Edit) configfs.FormResult {
	return configfs.Form(s.dec.file, file, []byte(text), edits)
}

// UnsetSecrets names the secret variables of a file whose value is not saved.
func (s *Store) UnsetSecrets(file string) ([]string, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	e, ok := s.folder.Get(file)
	if !ok || e.Value == nil {
		return nil, fmt.Errorf("%w: %s", ErrNotFound, file)
	}
	saved, err := s.o.Secrets.Names()
	if err != nil {
		return nil, err
	}
	set := map[string]bool{}
	for _, n := range saved {
		set[n] = true
	}
	out := []string{}
	for _, v := range e.Value.Variables {
		if v.Secret != "" && !set[SecretNameOf(v.Secret)] {
			out = append(out, v.Name)
		}
	}
	return out, nil
}
