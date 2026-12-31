package taskfiles

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"sort"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
)

type Status string

// Statuses of FileResult.
const (
	StatusAccepted  Status = "accepted"
	StatusInvalid   Status = "invalid"
	StatusRestored  Status = "restored"
	StatusUnchanged Status = "unchanged"
	StatusIgnored   Status = "ignored"
)

type FileResult struct {
	Path   string
	Status Status
	// Message says why for every status but accepted and unchanged; invalid ends in what to change.
	// An accepted draft written for another step carries a note.
	Message string
	// Line is the 1-based line of an invalid file's problem, 0 when unknown.
	Line int
	// Proof is set once per proof unit, on its proof.md entry.
	Proof *ProofResult
}

type Result struct {
	Files []FileResult
}

type Counts struct {
	Accepted, Invalid int
}

// Counts tallies the files that count in the summary: ignored, unchanged and restored do not.
func (r Result) Counts() Counts {
	var c Counts
	for _, f := range r.Files {
		switch f.Status {
		case StatusAccepted:
			c.Accepted++
		case StatusInvalid:
			c.Invalid++
		}
	}
	return c
}

// Touched reports whether any file changed state: anything but unchanged and ignored.
func (r Result) Touched() bool {
	for _, f := range r.Files {
		if f.Status != StatusUnchanged && f.Status != StatusIgnored {
			return true
		}
	}
	return false
}

type Session struct {
	// Key identifies the session; it is recorded as the accepting writer of each file.
	Key  string
	Role Role
	// Step is the task's current step id, which the draft file must carry.
	Step string
}

type Request struct {
	TaskID string
	// Paths limits the call to these paths; empty scans the whole task folder.
	Paths   []string
	Session Session
}

type Config struct {
	Index Index
	// Open returns the store of a task's folder.
	Open     func(taskID string) (store.Store, error)
	Handlers map[Kind]Handler
	// Proof wires the proof unit; nil leaves proof paths unhandled.
	Proof  *ProofConfig
	Events ProofEvents
	Now    func() time.Time
}

type Service struct {
	cfg Config
}

func New(cfg Config) *Service {
	if cfg.Now == nil {
		cfg.Now = time.Now
	}
	return &Service{cfg: cfg}
}

const maxIgnoredReported = 10

func sum(b []byte) string {
	h := sha256.Sum256(b)
	return hex.EncodeToString(h[:])
}

func (s *Service) nowMs() int64 { return s.cfg.Now().UnixMilli() }

func writerName(r Role, key string) string {
	if key != "" {
		return key
	}
	return string(r)
}

// Submit validates and diffs each changed task file, applies every change and restores the files
// Kira owns.
func (s *Service) Submit(ctx context.Context, req Request) (Result, error) {
	run, err := s.newRun(ctx, req)
	if err != nil {
		return Result{}, err
	}
	entries, err := run.list()
	if err != nil {
		return Result{}, err
	}
	paths, bad := s.targets(ctx, run.st, req, run.present, run.byPath, run.truncated)
	run.out = append(run.out, bad...)
	run.over = s.sizeProblems(entries)
	units := run.units(paths)
	run.files(paths, units)
	return Result{Files: run.out}, nil
}

const (
	outsideChanged = "changed outside an agent's tool call, not applied. If the change is yours, save the file again."
	outsideRemoved = "removed outside an agent's tool call, not applied. If you removed it, restore it and remove it again."
)

// Unapplied names which of paths differ from the accepted copy. It reads only: nothing is applied
// and no row is written.
func (s *Service) Unapplied(ctx context.Context, taskID string, paths []string) ([]FileResult, error) {
	run, err := s.newRun(ctx, Request{TaskID: taskID})
	if err != nil {
		return nil, err
	}
	if _, err := run.list(); err != nil {
		return nil, err
	}
	var out []FileResult
	for _, rel := range paths {
		if fr := run.unapplied(rel); fr.Path != "" {
			out = append(out, fr)
		}
	}
	return out, nil
}

func (r *submitRun) unapplied(rel string) FileResult {
	e, exists := r.present[rel]
	if !exists && r.truncated {
		return FileResult{}
	}
	row := r.byPath[rel]
	class := Classify(rel)
	if res, done := skipPath(rel, e, exists, class, r.s.cfg.Handlers[class.Kind]); done {
		if res.Status == StatusInvalid {
			return res
		}
		return FileResult{}
	}
	if res, done := settledFile(rel, e, exists, row); done {
		if res.Status == StatusInvalid {
			return res
		}
		return FileResult{}
	}
	invalid := func(msg string) FileResult { return FileResult{Path: rel, Status: StatusInvalid, Message: msg} }
	want, open := r.intents[rel]
	if !exists {
		if row.TaskID == "" || (open && want == "") {
			return FileResult{}
		}
		return invalid(rel + ": " + outsideRemoved)
	}
	if row.Review == model.TaskFileInvalid && row.Size == e.Size && row.Version == string(e.Version) {
		return invalid(row.Problem)
	}
	raw, _, err := r.st.Read(r.ctx, rel, MaxBytes(class.Kind, rel))
	if err == nil {
		hash := sum(raw)
		if (open && want == hash) || (row.TaskID != "" && hash == row.AcceptedSHA256) {
			return FileResult{}
		}
	}
	return invalid(rel + ": " + outsideChanged)
}

// newRun loads the task's store, index rows and open writes.
func (s *Service) newRun(ctx context.Context, req Request) (*submitRun, error) {
	st, err := s.cfg.Open(req.TaskID)
	if err != nil {
		return nil, err
	}
	rows, err := s.cfg.Index.Files(req.TaskID)
	if err != nil {
		return nil, err
	}
	intents, err := s.cfg.Index.Intents()
	if err != nil {
		return nil, err
	}
	run := &submitRun{s: s, ctx: ctx, st: st, req: req, byPath: make(map[string]model.TaskFile, len(rows)), intents: map[string]string{}}
	for _, in := range intents {
		if in.TaskID == req.TaskID {
			run.intents[in.RelPath] = in.SHA256
		}
	}
	for _, r := range rows {
		run.byPath[r.RelPath] = r
	}
	return run, nil
}

type submitRun struct {
	s       *Service
	ctx     context.Context
	st      store.Store
	req     Request
	byPath  map[string]model.TaskFile
	present map[string]store.Entry
	over    map[string]string
	// intents maps an open Kira write's path to the hash it writes, "" for a delete.
	intents map[string]string
	// truncated: listing stopped at the file cap, so a path missing from present is unknown.
	truncated bool
	out       []FileResult
}

// list reads the folder; one over the file cap is an invalid result, not an error.
func (r *submitRun) list() ([]store.Entry, error) {
	entries, err := r.st.List(r.ctx, store.ListOptions{MaxDepth: MaxDepth, MaxFiles: MaxFilesPerTask})
	if errors.Is(err, store.ErrTooManyFiles) {
		r.truncated = true
		r.out = append(r.out, FileResult{Path: ".", Status: StatusInvalid,
			Message: fmt.Sprintf("the task folder holds more than %d files; remove some.", MaxFilesPerTask)})
	} else if err != nil {
		return nil, err
	}
	r.present = make(map[string]store.Entry, len(entries))
	for _, e := range entries {
		r.present[e.Rel] = e
	}
	return entries, nil
}

func (r *submitRun) add(fr FileResult) {
	if fr.Path == "" {
		return
	}
	r.out = append(r.out, fr)
}

func (r *submitRun) units(paths []string) map[string]bool {
	done := map[string]bool{}
	if r.s.cfg.Proof == nil {
		return done
	}
	for _, slug := range unitSlugs(paths) {
		done[slug] = true
		if r.truncated && r.unitUnlisted(slug) {
			continue
		}
		r.add(r.s.unit(r.ctx, r.st, r.req, slug, r.present, r.byPath, r.over))
	}
	return done
}

// unitUnlisted: a proof file lies outside a truncated listing, so a delete cannot be told.
func (r *submitRun) unitUnlisted(slug string) bool {
	for rel := range r.byPath {
		if Classify(rel).Slug == slug {
			if _, ok := r.present[rel]; !ok {
				return true
			}
		}
	}
	return false
}

// files runs each remaining path alone, skipping proof unit files.
func (r *submitRun) files(paths []string, units map[string]bool) {
	ignored := 0
	hinted := map[string]bool{}
	for _, rel := range paths {
		if c := Classify(rel); c.Slug != "" && units[c.Slug] {
			continue
		}
		e, ok := r.present[rel]
		fr := r.s.one(r.ctx, r.st, r.req, rel, e, ok, r.byPath[rel], r.over, r.intents)
		if fr.Status == StatusInvalid && hinted[fr.Path] {
			continue
		}
		if fr.Status == StatusInvalid && ProofFolderHint(rel) != "" {
			hinted[fr.Path] = true
		}
		if fr.Status == StatusIgnored {
			if ignored++; ignored > maxIgnoredReported {
				continue
			}
		}
		r.add(fr)
	}
	if ignored > maxIgnoredReported {
		r.out = append(r.out, FileResult{Path: ".", Status: StatusIgnored, Message: fmt.Sprintf("and %d more files that are not task files.", ignored-maxIgnoredReported)})
	}
}

// targets lists the paths a call looks at in path order, plus an invalid result per unusable named
// path.
func (s *Service) targets(ctx context.Context, st store.Store, req Request, present map[string]store.Entry, rows map[string]model.TaskFile, truncated bool) ([]string, []FileResult) {
	var out []string
	var bad []FileResult
	if len(req.Paths) > 0 {
		for _, p := range req.Paths {
			if msg := namedProblem(ctx, st, p, present, rows, truncated); msg != "" {
				bad = append(bad, FileResult{Path: p, Status: StatusInvalid, Message: msg})
			} else if !slices.Contains(out, p) {
				out = append(out, p)
			}
		}
	} else {
		for p, e := range present {
			if !e.Dir {
				out = append(out, p)
			}
		}
		for p := range rows {
			if _, ok := present[p]; !ok && !truncated {
				out = append(out, p)
			}
		}
		for p, e := range present { // a folder at the depth limit is not Details
			if e.Dir && Classify(p+"/x").Kind == KindIgnored && !strings.HasPrefix(p, ".") {
				out = append(out, p+"/")
			}
		}
	}
	sort.Strings(out)
	return out, bad
}

// namedProblem is why a named path cannot be processed, "" when it can.
func namedProblem(ctx context.Context, st store.Store, p string, present map[string]store.Entry, rows map[string]model.TaskFile, truncated bool) string {
	if err := store.ValidRel(p); err != nil {
		return p + ": not a path inside the task folder; use a relative path like notes/a.md."
	}
	if truncated && !hasEntry(p, present, nil) {
		if _, err := st.Stat(ctx, strings.TrimSuffix(p, "/")); err == nil {
			return fmt.Sprintf("%s: not read, the task folder holds more than %d files; remove some.", p, MaxFilesPerTask)
		}
	}
	if !hasEntry(p, present, rows) {
		return p + ": no such file in the task folder."
	}
	return ""
}

// hasEntry reports a file or folder in the task folder, or an indexed file deleted since.
func hasEntry(rel string, present map[string]store.Entry, rows map[string]model.TaskFile) bool {
	trimmed := strings.TrimSuffix(rel, "/")
	if _, ok := present[trimmed]; ok {
		return true
	}
	for p := range rows {
		if p == trimmed || strings.HasPrefix(p, trimmed+"/") {
			return true
		}
	}
	return false
}

// sizeProblems maps a path to its cap message when the task or proof folder is over total.
func (s *Service) sizeProblems(entries []store.Entry) map[string]string {
	var total int64
	proofs := map[string]int64{}
	for _, e := range entries {
		if e.Dir {
			continue
		}
		total += e.Size
		if c := Classify(e.Rel); c.Slug != "" {
			proofs[c.Slug] += e.Size
		}
	}
	out := map[string]string{}
	for _, e := range entries {
		if e.Dir {
			continue
		}
		switch c := Classify(e.Rel); {
		case total > MaxBytesPerTask:
			out[e.Rel] = fmt.Sprintf("the task folder is %d MiB; the limit is %d MiB. Remove files.", total>>20, MaxBytesPerTask>>20)
		case c.Slug != "" && proofs[c.Slug] > MaxBytesPerProof:
			out[e.Rel] = fmt.Sprintf("proofs/%s is %d MiB; the limit is %d MiB per proof.", c.Slug, proofs[c.Slug]>>20, MaxBytesPerProof>>20)
		}
	}
	return out
}

// one processes a single path.
func (s *Service) one(ctx context.Context, st store.Store, req Request, rel string, e store.Entry, exists bool, row model.TaskFile, over map[string]string, intents map[string]string) FileResult {
	hasRow := row.TaskID != ""
	class := Classify(rel)
	h := s.cfg.Handlers[class.Kind]
	if res, done := skipPath(rel, e, exists, class, h); done {
		return res
	}
	fail := func(msg string, line int) FileResult {
		return s.markInvalid(req, rel, class, row, hasRow, e, msg, line)
	}
	if res, done := settledFile(rel, e, exists, row); done {
		return res
	}
	if msg, tooBig := over[rel]; tooBig && exists {
		return fail(rel+": "+msg, 0)
	}
	if !exists {
		if hash, open := intents[rel]; open && hash == "" {
			return FileResult{} // Kira is deleting it
		}
		return s.gone(ctx, req, rel, class, h, row, hasRow)
	}
	raw, info, err := st.Read(ctx, rel, MaxBytes(class.Kind, rel))
	switch {
	case errors.Is(err, store.ErrTooLarge):
		return fail(fmt.Sprintf("%s: too large, the limit is %d KiB.", rel, MaxBytes(class.Kind, rel)>>10), 0)
	case err != nil:
		return fail(fmt.Sprintf("%s: cannot read it: %v", rel, err), 0)
	}
	hash := sum(raw)
	if want, open := intents[rel]; open && want == hash {
		return FileResult{} // Kira is mid-write: its own transaction records the file
	}
	if hasRow && hash == row.AcceptedSHA256 {
		row.Size, row.Version, row.SHA256 = info.Size, string(info.Version), hash
		row.Review, row.Problem = model.TaskFileAccepted, ""
		if err := s.cfg.Index.InTx(func(tx Tx) error { return tx.PutFile(row) }); err != nil {
			return fail(rel+": "+err.Error(), 0)
		}
		return FileResult{Path: rel, Status: StatusUnchanged}
	}
	if class.Kind.KiraOwned() {
		return s.restoreResult(ctx, req.TaskID, rel)
	}
	parsed, err := h.Parse(rel, class, raw)
	if err != nil {
		var pe *ParseError
		if errors.As(err, &pe) {
			return fail(fmt.Sprintf("%s: %s", rel, pe.Error()), pe.Line)
		}
		return fail(fmt.Sprintf("%s: %v", rel, err), 0)
	}
	return s.decide(ctx, req, rel, class, h, parsed, info, hash, row, hasRow)
}

// skipPath short-circuits a path that is no task file.
func skipPath(rel string, e store.Entry, exists bool, class Class, h Handler) (FileResult, bool) {
	if hint := ProofFolderHint(rel); hint != "" {
		if !exists && !strings.HasSuffix(rel, "/") {
			return FileResult{}, true
		}
		return FileResult{Path: hintPath(rel), Status: StatusInvalid, Message: hint}, true
	}
	if strings.HasSuffix(rel, "/") {
		return FileResult{Path: rel, Status: StatusIgnored, Message: "not a task file."}, true
	}
	if class.Kind == KindIgnored || h == nil {
		if !exists || strings.HasPrefix(e.Rel, ".") || strings.Contains(rel, "/.") {
			return FileResult{}, true
		}
		return FileResult{Path: rel, Status: StatusIgnored, Message: "not a task file."}, true
	}
	return FileResult{}, false
}

// settledFile answers a present file that needs no read: refused, or unchanged since accepted.
func settledFile(rel string, e store.Entry, exists bool, row model.TaskFile) (FileResult, bool) {
	if !exists {
		return FileResult{}, false
	}
	if e.Refused != "" {
		return FileResult{Path: rel, Status: StatusInvalid, Message: fmt.Sprintf("%s: refused, it is a %s. Use a plain file.", rel, e.Refused)}, true
	}
	if row.TaskID != "" && row.Review == model.TaskFileAccepted && row.Size == e.Size && string(e.Version) == row.Version {
		return FileResult{Path: rel, Status: StatusUnchanged}, true
	}
	return FileResult{}, false
}

func (s *Service) markInvalid(req Request, rel string, class Class, row model.TaskFile, hasRow bool, e store.Entry, msg string, line int) FileResult {
	if !hasRow {
		row = model.TaskFile{TaskID: req.TaskID, RelPath: rel, Kind: string(class.Kind)}
	}
	row.Size, row.Version, row.Review, row.Problem = e.Size, string(e.Version), model.TaskFileInvalid, msg
	if err := s.cfg.Index.InTx(func(tx Tx) error { return tx.PutFile(row) }); err != nil {
		slog.Warn("taskfiles: record invalid file", "scope", "ade", "task", req.TaskID, "path", rel, "err", err)
	}
	return FileResult{Path: rel, Status: StatusInvalid, Message: msg, Line: line}
}

// gone handles a path with an index row and no file.
func (s *Service) gone(ctx context.Context, req Request, rel string, class Class, h Handler, row model.TaskFile, hasRow bool) FileResult {
	if !hasRow {
		return FileResult{}
	}
	if class.Kind.KiraOwned() {
		return s.restoreResult(ctx, req.TaskID, rel)
	}
	return s.decide(ctx, req, rel, class, h, nil, store.Info{}, "", row, hasRow)
}

// decide diffs and applies every change in one transaction. A draft written for another step lands
// with a note.
func (s *Service) decide(ctx context.Context, req Request, rel string, class Class, h Handler, parsed Parsed, info store.Info, hash string, row model.TaskFile, hasRow bool) FileResult {
	var res FileResult
	err := s.cfg.Index.InTx(func(tx Tx) error {
		changes, err := h.Diff(ctx, tx, req.TaskID, rel, class, parsed)
		if err != nil {
			return err
		}
		if len(changes) == 0 {
			res = FileResult{Path: rel, Status: StatusUnchanged}
			return s.putRow(tx, req, rel, class, row, hasRow, info, hash, model.TaskFileAccepted, "", true)
		}
		if parsed != nil {
			err = h.Apply(ctx, tx, req.TaskID, rel, class, parsed, changes)
		} else {
			err = h.Remove(ctx, tx, req.TaskID, rel, class)
		}
		if err != nil {
			return err
		}
		res = FileResult{Path: rel, Status: StatusAccepted}
		if stale := req.Session.Role.Agent() && class.Kind == KindDraft && req.Session.Step != "" && class.Step != req.Session.Step; stale {
			res.Message = fmt.Sprintf("%s: written for %s; the task is on %s.", rel, class.Step, req.Session.Step)
		}
		if parsed == nil {
			return tx.DeleteFile(req.TaskID, rel)
		}
		return s.putRow(tx, req, rel, class, row, hasRow, info, hash, model.TaskFileAccepted, "", true)
	})
	if err != nil {
		return FileResult{Path: rel, Status: StatusInvalid, Message: fmt.Sprintf("%s: could not apply: %v", rel, err)}
	}
	return res
}

// putRow writes the index row; accept moves the accepted copy to this hash.
func (s *Service) putRow(tx Tx, req Request, rel string, class Class, row model.TaskFile, hasRow bool, info store.Info, hash, review, problem string, accept bool) error {
	if !hasRow {
		row = model.TaskFile{TaskID: req.TaskID, RelPath: rel}
	}
	row.Kind, row.Size, row.Version, row.SHA256 = string(class.Kind), info.Size, string(info.Version), hash
	row.Review, row.Problem = review, problem
	if accept {
		row.AcceptedSHA256, row.AcceptedBy, row.AcceptedAt = hash, writerName(req.Session.Role, req.Session.Key), s.nowMs()
	}
	return tx.PutFile(row)
}
