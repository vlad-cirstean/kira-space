package runnertest

import (
	"io/fs"
	"math/rand/v2"
	"sync"
	"syscall"

	"github.com/kirathecat/kira-studio/internal/runner/journal"
)

// FS wraps a journal.FS and injects the failures a disk gives: torn and partial writes, failed
// fsync, and ENOSPC after a byte budget until healed.
type FS struct {
	journal.FS

	mu       sync.Mutex
	r        *rand.Rand
	budget   int64 // bytes left before ENOSPC; negative means unlimited
	tearProb float64
	syncProb float64
	torn     int // writes that failed after writing a prefix
	full     int // writes that hit ENOSPC
	syncFail int
}

// NewFS wraps inner, drawing from r.
func NewFS(inner journal.FS, r *rand.Rand) *FS { return &FS{FS: inner, r: r, budget: -1} }

// Chaos makes each write fail with probability tear (after writing a random prefix, so the record
// is torn) and each fsync with probability sync.
func (f *FS) Chaos(tear, sync float64) {
	f.mu.Lock()
	f.tearProb, f.syncProb = tear, sync
	f.mu.Unlock()
}

// FillAfter lets n more bytes through, then every write returns ENOSPC until Heal.
func (f *FS) FillAfter(n int64) {
	f.mu.Lock()
	f.budget = n
	f.mu.Unlock()
}

// Heal frees the disk.
func (f *FS) Heal() {
	f.mu.Lock()
	f.budget = -1
	f.mu.Unlock()
}

func (f *FS) OpenFile(name string, flag int, perm fs.FileMode) (journal.File, error) {
	file, err := f.FS.OpenFile(name, flag, perm)
	if err != nil {
		return nil, err
	}
	return &faultFile{File: file, fs: f}, nil
}

type faultFile struct {
	journal.File
	fs *FS
}

func (w *faultFile) Write(p []byte) (int, error) {
	f := w.fs
	f.mu.Lock()
	var cut int
	var err error
	switch {
	case f.budget >= 0 && int64(len(p)) > f.budget:
		cut, err = int(f.budget), syscall.ENOSPC
		f.budget = 0
		f.full++
	case f.tearProb > 0 && f.r.Float64() < f.tearProb:
		cut, err = f.r.IntN(len(p)+1), syscall.EIO
		f.torn++
	default:
		if f.budget >= 0 {
			f.budget -= int64(len(p))
		}
		cut = len(p)
	}
	f.mu.Unlock()
	if err == nil {
		return w.File.Write(p)
	}
	n, werr := w.File.Write(p[:cut])
	if werr != nil {
		return n, werr
	}
	return n, err
}

func (w *faultFile) Sync() error {
	f := w.fs
	f.mu.Lock()
	fail := f.syncProb > 0 && f.r.Float64() < f.syncProb
	if fail {
		f.syncFail++
	}
	f.mu.Unlock()
	if fail {
		return syscall.EIO
	}
	return w.File.Sync()
}

// Counts is a snapshot of the injected failures.
func (f *FS) Counts() (torn, full, syncFail int) {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.torn, f.full, f.syncFail
}
