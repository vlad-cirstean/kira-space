// Package maskrules manages mask rules between storage (repos.MaskRulesRepo, MaskKeysRepo) and two consumers: dbmcp's
// render path (MaskSetFor) and bridge's IPC for the Privacy tab and the grid header menu.
package maskrules

import (
	"encoding/hex"
	"fmt"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mask"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/configfs"
)

// Service holds the rule and key repos, the connection files that own the rules and a per-connection read cache:
// MaskSetFor is on run_query's hot path, and a rule set changes only through a connection file, which calls Invalidate.
type Service struct {
	rules *repos.MaskRulesRepo
	keys  *repos.MaskKeysRepo
	files Files

	mu    sync.Mutex
	cache map[string]mask.Set // connectionID -> resolved Set; cleared for a connection on any write to it
	// gen counts invalidations per connection: MaskSetFor stores a folded set only if none landed since it started
	// reading, so a racing write never leaves a stale set cached.
	gen map[string]uint64

	afterRead func() // test seam: runs between MaskSetFor's query and its store
}

// Files is the connection files: where every rule is written.
type Files interface {
	RecordOf(id string) (connfiles.Record, bool)
	Patch(id string, sets ...configfs.NodeSet) error
}

// New constructs a Service over the two repos it owns and the files that hold the rules.
func New(rules *repos.MaskRulesRepo, keys *repos.MaskKeysRepo, files Files) *Service {
	return &Service{rules: rules, keys: keys, files: files, cache: map[string]mask.Set{}, gen: map[string]uint64{}}
}

// List returns every rule on connectionID, repo order (lower(table_name), lower(column_name)).
func (s *Service) List(connectionID string) ([]model.MaskRule, error) {
	return s.rules.ListForConnection(connectionID)
}

// Upsert validates one rule and writes it into the connection's file, the source of truth (rows are a projection); a
// number rule never correlates (mask.Apply enforces it again), a blank table_name means "*", and a bad file is refused, never edited.
func (s *Service) Upsert(connectionID string, f model.MaskRuleFields) (model.MaskRule, error) {
	if !model.ValidMaskKind(string(f.Kind)) {
		return model.MaskRule{}, model.Invalid("maskrules: invalid kind %q", f.Kind)
	}
	if strings.TrimSpace(f.ColumnName) == "" {
		return model.MaskRule{}, model.Invalid("maskrules: column name is required")
	}
	if strings.TrimSpace(f.TableName) == "" {
		f.TableName = "*"
	}
	if f.Kind == model.MaskKindNumber {
		f.Correlate = false
	}
	rec, ok := s.files.RecordOf(connectionID)
	if !ok {
		return model.MaskRule{}, connfiles.IPCError(connfiles.ErrNotFound)
	}
	next := make([]connfiles.Mask, 0, len(rec.File.Masks)+1)
	replaced := false
	for _, m := range rec.File.Masks {
		if sameColumn(m.MaskFields(), f) {
			if !replaced {
				next = append(next, connfiles.MaskOf(f))
			}
			replaced = true
			continue
		}
		next = append(next, m)
	}
	if !replaced {
		next = append(next, connfiles.MaskOf(f))
	}
	if err := s.files.Patch(connectionID, configfs.NodeSet{Path: []string{"masks"}, Value: next}); err != nil {
		return model.MaskRule{}, connfiles.IPCError(err)
	}
	s.Invalidate(connectionID)
	rows, err := s.rules.ListForConnection(connectionID)
	if err != nil {
		return model.MaskRule{}, err
	}
	for _, r := range rows {
		if sameColumn(model.MaskRuleFields{TableName: r.TableName, ColumnName: r.ColumnName}, f) {
			return r, nil
		}
	}
	return model.MaskRule{}, fmt.Errorf("maskrules: rule %s.%s is not readable after the write", f.TableName, f.ColumnName)
}

func sameColumn(a, b model.MaskRuleFields) bool {
	return strings.EqualFold(a.TableName, b.TableName) && strings.EqualFold(strings.TrimSpace(a.ColumnName), strings.TrimSpace(b.ColumnName))
}

// Remove deletes one rule by id from its connection's file; idempotent, since the grid header menu's "Not PII" can race an edit.
func (s *Service) Remove(id string) error {
	existing, err := s.rules.Get(id)
	if err != nil {
		return err
	}
	if existing == nil {
		return nil
	}
	rec, ok := s.files.RecordOf(existing.ConnectionID)
	if !ok {
		return nil
	}
	gone := model.MaskRuleFields{TableName: existing.TableName, ColumnName: existing.ColumnName}
	next := make([]connfiles.Mask, 0, len(rec.File.Masks))
	for _, m := range rec.File.Masks {
		if !sameColumn(m.MaskFields(), gone) {
			next = append(next, m)
		}
	}
	if err := s.files.Patch(existing.ConnectionID, configfs.NodeSet{Path: []string{"masks"}, Value: next}); err != nil {
		return connfiles.IPCError(err)
	}
	s.Invalidate(existing.ConnectionID)
	return nil
}

// RegenerateKey mints a new correlation key for connectionID, discarding the old one; rotation is manual, and every
// masked correlation tag for the connection changes.
func (s *Service) RegenerateKey(connectionID string) error {
	if err := s.keys.Regenerate(connectionID); err != nil {
		return err
	}
	s.Invalidate(connectionID)
	return nil
}

// Counts returns every connection id with at least one rule, mapped to its rule count (the Settings glance).
func (s *Service) Counts() (map[string]int, error) {
	return s.rules.CountByConnection()
}

// MaskSetFor resolves connectionID's folded rule set and Masker for dbmcp's render path; no rules returns a Set with
// an empty Rules map (dbmcp decides whether that means no masking).
func (s *Service) MaskSetFor(connectionID string) (mask.Set, error) {
	s.mu.Lock()
	if cached, ok := s.cache[connectionID]; ok {
		s.mu.Unlock()
		return cached, nil
	}
	startGen := s.gen[connectionID]
	s.mu.Unlock()

	rows, err := s.rules.ListForConnection(connectionID)
	if err != nil {
		return mask.Set{}, err
	}
	if s.afterRead != nil {
		s.afterRead()
	}
	if len(rows) == 0 {
		set := mask.Set{Masker: mask.New(nil)}
		s.store(connectionID, startGen, set)
		return set, nil
	}

	// Conflict fold: two rules on one column name (different table_name) collapse to the stricter, per mask.Stricter.
	folded := map[string]mask.Rule{}
	for _, row := range rows {
		r := mask.Rule{Kind: mask.Kind(row.Kind), KeepHint: row.KeepHint, Correlate: row.Correlate}
		key := strings.ToLower(row.ColumnName)
		if existing, ok := folded[key]; ok {
			folded[key] = mask.Stricter(existing, r)
		} else {
			folded[key] = r
		}
	}

	// Lazy key: minted only if some folded rule correlates; redact-only or number-only connections never get one.
	needsKey := false
	for _, r := range folded {
		if r.Correlate {
			needsKey = true
			break
		}
	}
	var key []byte
	if needsKey {
		k, err := s.keys.EnsureKey(connectionID)
		if err != nil {
			return mask.Set{}, err
		}
		key = k
	}

	set := mask.Set{Masker: mask.New(key), Rules: folded}
	s.store(connectionID, startGen, set)
	return set, nil
}

// CorrelationKeyHex returns the hex correlation key, minting one when a correlating rule exists and none does. The grid
// preview computes tags with Web Crypto to match MCP byte for byte, so the renderer needs the raw key: the one seam
// sending it out of process. The renderer is not the adversary the MCP path defends against (a connection password
// already reaches it via Reveal). An unused minted key is harmless.
func (s *Service) CorrelationKeyHex(connectionID string) (string, error) {
	rows, err := s.rules.ListForConnection(connectionID)
	if err != nil {
		return "", err
	}
	needsKey := false
	for _, r := range rows {
		if r.Correlate {
			needsKey = true
			break
		}
	}
	if !needsKey {
		return "", nil
	}
	key, err := s.keys.EnsureKey(connectionID)
	if err != nil {
		return "", err
	}
	return hex.EncodeToString(key), nil
}

func (s *Service) store(connectionID string, startGen uint64, set mask.Set) {
	s.mu.Lock()
	if s.gen[connectionID] == startGen {
		s.cache[connectionID] = set
	}
	s.mu.Unlock()
}

// Invalidate drops connectionID's cached rule set; the connection files loader calls it when a file
// changes the masks.
func (s *Service) Invalidate(connectionID string) {
	s.mu.Lock()
	delete(s.cache, connectionID)
	s.gen[connectionID]++
	s.mu.Unlock()
}
