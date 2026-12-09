package hoststore

import (
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"maps"
	"path"
	"slices"
	"sort"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/internal/fileservice"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
)

const (
	indexName = "index.json"
	dataDir   = "files"
)

// cached is what the copy knows about one path. Data says whether its bytes are on disk.
type cached struct {
	Size    int64         `json:"size"`
	Version store.Version `json:"version"`
	Dir     bool          `json:"dir,omitempty"`
	Refused string        `json:"refused,omitempty"`
	Data    bool          `json:"data,omitempty"`
}

// offlineCopy is the offline copy of one task folder: file bytes under files/, one index of what is
// known. It is private to the desktop user.
// index maps a relative path to what the copy knows of it.
type index map[string]cached

type offlineCopy struct {
	mu  sync.Mutex
	svc *fileservice.Service
	idx index
	// holds counts the open batches; while any is open the index is saved once, when the last
	// closes, instead of after every change.
	holds int
	dirty bool
}

func openCopy(dir string) (*offlineCopy, error) {
	svc, err := fileservice.New(fileservice.Policy{Root: dir, Private: true})
	if err != nil {
		return nil, fmt.Errorf("hoststore: offline copy: %w", err)
	}
	c := &offlineCopy{svc: svc, idx: index{}}
	if raw, err := svc.ReadFile(indexName); err == nil {
		// An unreadable index is a cold cache, not an error: the next list rebuilds it.
		if json.Unmarshal(raw, &c.idx) != nil || c.idx == nil {
			c.idx = index{}
		}
	}
	return c, nil
}

func dataName(rel string) string { return path.Join(dataDir, rel) }

// hold batches index saves until the returned func runs: a sync that caches thousands of files
// writes the index once, not once per file.
func (c *offlineCopy) hold() func() {
	c.mu.Lock()
	c.holds++
	c.mu.Unlock()
	return func() {
		c.mu.Lock()
		defer c.mu.Unlock()
		if c.holds--; c.holds == 0 && c.dirty {
			c.dirty = false
			_ = c.writeIndexLocked() // a failed save only leaves the copy colder
		}
	}
}

// saveLocked writes the index, or marks it for the batch's end; the caller holds mu.
func (c *offlineCopy) saveLocked() error {
	if c.holds > 0 {
		c.dirty = true
		return nil
	}
	return c.writeIndexLocked()
}

func (c *offlineCopy) writeIndexLocked() error {
	raw, err := json.Marshal(c.idx)
	if err != nil {
		return err
	}
	_, err = c.svc.Write(indexName, raw, fileservice.WriteOptions{})
	return err
}

func entryOf(i store.Info, refused string, data bool) cached {
	return cached{Size: i.Size, Version: i.Version, Dir: i.Dir, Refused: refused, Data: data}
}

// putFile stores a file's bytes and info.
func (c *offlineCopy) putFile(rel string, data []byte, i store.Info) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	if _, err := c.svc.Write(dataName(rel), data, fileservice.WriteOptions{}); err != nil {
		return err
	}
	c.idx[rel] = entryOf(i, "", true)
	return c.saveLocked()
}

// putInfo records a path whose bytes are not kept. A file whose version moved loses the bytes it
// had, since they no longer match.
func (c *offlineCopy) putInfo(rel string, i store.Info, refused string) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	old, had := c.idx[rel]
	keep := had && old.Data && old.Version == i.Version
	if had && old.Data && !keep {
		_ = c.svc.RemoveAll(dataName(rel))
	}
	c.idx[rel] = entryOf(i, refused, keep)
	return c.saveLocked()
}

// applyList makes the index match a listing of depth segments: a file or a depth-limit folder the
// listing lacks is gone. A cut listing only adds and updates. Folders above the limit are never
// listed, so they stay until their path is dropped.
func (c *offlineCopy) applyList(entries []store.Entry, depth int, complete bool) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	seen := make(map[string]bool, len(entries))
	for _, e := range entries {
		seen[e.Rel] = true
		old := c.idx[e.Rel]
		keep := old.Data && old.Version == e.Version && !e.Dir
		if old.Data && !keep {
			_ = c.svc.RemoveAll(dataName(e.Rel))
		}
		c.idx[e.Rel] = entryOf(e.Info, e.Refused, keep)
	}
	if complete {
		for rel, old := range c.idx {
			segs := strings.Count(rel, "/") + 1
			if !seen[rel] && segs <= depth && (!old.Dir || segs == depth) {
				if old.Data {
					_ = c.svc.RemoveAll(dataName(rel))
				}
				delete(c.idx, rel)
			}
		}
	}
	return c.saveLocked()
}

// forget drops a path and everything below it.
func (c *offlineCopy) forget(rel string) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.dropLocked(rel)
	return c.saveLocked()
}

func (c *offlineCopy) dropLocked(rel string) {
	_ = c.svc.RemoveAll(dataName(rel))
	delete(c.idx, rel)
	for k := range c.idx {
		if _, below := strings.CutPrefix(k, rel+"/"); below {
			delete(c.idx, k)
		}
	}
}

// rename moves a path and everything below it.
func (c *offlineCopy) rename(from, to string) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.dropLocked(to)
	if _, err := c.svc.Stat(dataName(from)); err == nil {
		if err := c.svc.Rename(dataName(from), dataName(to), fileservice.RenameOptions{}); err != nil && !errors.Is(err, fs.ErrNotExist) {
			return err
		}
	}
	moved := map[string]cached{}
	for k, v := range c.idx {
		if _, below := strings.CutPrefix(k, from+"/"); below || k == from {
			moved[to+strings.TrimPrefix(k, from)] = v
			delete(c.idx, k)
		}
	}
	for k, v := range moved {
		c.idx[k] = v
	}
	return c.saveLocked()
}

func infoOfKept(e cached) store.Info {
	return store.Info{Size: e.Size, Version: e.Version, Dir: e.Dir, Stale: true}
}

func (c *offlineCopy) info(rel string) (store.Info, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	e, ok := c.idx[rel]
	return infoOfKept(e), ok
}

// read returns the cached bytes; data is false when the path is known but its bytes are not kept.
func (c *offlineCopy) read(rel string) (data []byte, i store.Info, known, kept bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	e, ok := c.idx[rel]
	if !ok {
		return nil, store.Info{}, false, false
	}
	if !e.Data {
		return nil, infoOfKept(e), true, false
	}
	b, err := c.svc.ReadFile(dataName(rel))
	if err != nil {
		return nil, infoOfKept(e), true, false
	}
	return b, infoOfKept(e), true, true
}

// current reports whether rel's bytes are kept at version v.
func (c *offlineCopy) current(rel string, v store.Version) bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	e := c.idx[rel]
	return e.Data && e.Version == v
}

// has reports whether rel's bytes are kept.
func (c *offlineCopy) has(rel string) bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.idx[rel].Data
}

// list is the offline listing: known paths in path order, a folder shown only at the depth limit,
// as the live listing does.
func (c *offlineCopy) list(opt store.ListOptions) ([]store.Entry, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	depth := max(opt.MaxDepth, 1)
	out := make([]store.Entry, 0, len(c.idx))
	for rel, e := range c.idx {
		segs := strings.Count(rel, "/") + 1
		if segs > depth || (e.Dir && segs < depth) {
			continue
		}
		out = append(out, store.Entry{Rel: rel, Info: infoOfKept(e), Refused: e.Refused})
	}
	// Walk order: depth first, by name within a folder, so "a/x" precedes "a.md".
	sort.Slice(out, func(i, j int) bool {
		return slices.Compare(strings.Split(out[i].Rel, "/"), strings.Split(out[j].Rel, "/")) < 0
	})
	if opt.MaxFiles > 0 && len(out) > opt.MaxFiles {
		return out[:opt.MaxFiles], store.ErrTooManyFiles
	}
	return out, nil
}

// snapshot copies the index, to see what a new listing changed.
func (c *offlineCopy) snapshot() index {
	c.mu.Lock()
	defer c.mu.Unlock()
	return maps.Clone(c.idx)
}

// goneBy lists the paths of before that a listing of depth segments would have shown but did not.
func goneBy(before index, entries []store.Entry, depth int) []string {
	seen := make(map[string]bool, len(entries))
	for _, e := range entries {
		seen[e.Rel] = true
	}
	var gone []string
	for rel, e := range before {
		segs := strings.Count(rel, "/") + 1
		if !seen[rel] && segs <= depth && (!e.Dir || segs == depth) {
			gone = append(gone, rel)
		}
	}
	return gone
}
