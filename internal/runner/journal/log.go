package journal

import (
	"bufio"
	"encoding/binary"
	"errors"
	"fmt"
	"hash/crc32"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"sync"
)

// DefaultSegmentSize is the segment rotation size.
const DefaultSegmentSize = 4 << 20

const (
	segExt   = ".seg"
	trimFile = "trim"
	filePerm = 0o600
	dirPerm  = 0o700
)

var (
	// ErrTooLarge: payload exceeds MaxPayload.
	ErrTooLarge = errors.New("journal: payload too large")
	// ErrClosed: the journal is closed.
	ErrClosed = errors.New("journal: closed")
	// ErrSeq: appended seq is zero or not above the last seq.
	ErrSeq = errors.New("journal: seq not increasing")
)

// LogOptions configure one segmented log.
type LogOptions struct {
	FS          FS    // default OS
	SegmentSize int64 // default DefaultSegmentSize
	// Retain keeps at least this many bytes of the newest segments; older ones are deleted
	// whole. Zero keeps everything.
	Retain int64
}

// Trim is the seq range deleted by retention: the oldest lost record and the newest.
type Trim struct{ From, To uint64 }

// RecoverReport describes what recover did to one log.
type RecoverReport struct {
	TruncatedBytes int64 // bytes cut: torn tails and dropped corrupt remainders
	Corrupt        bool  // a segment ended early on a bad record that was not a torn tail
}

// segment names are <first>.seg while active and <first>-<last>.seg once sealed. The seal makes
// a sealed segment cut short at a record boundary detectable.
type segment struct {
	named  uint64 // seq in the file name, the seq of the first record when it was created
	sealed uint64 // last seq in the file name, 0 while unsealed
	first  uint64 // seq of the first record; 0 while empty
	last   uint64 // seq of the last record; 0 while empty
	size   int64
}

func (s segment) name() string {
	if s.sealed != 0 {
		return fmt.Sprintf("%020d-%020d%s", s.named, s.sealed, segExt)
	}
	return fmt.Sprintf("%020d%s", s.named, segExt)
}

func parseSegName(n string) (named, sealed uint64, ok bool) {
	base, found := strings.CutSuffix(n, segExt)
	if !found {
		return 0, 0, false
	}
	a, b, hasLast := strings.Cut(base, "-")
	var err error
	if named, err = strconv.ParseUint(a, 10, 64); err != nil {
		return 0, 0, false
	}
	if hasLast {
		if sealed, err = strconv.ParseUint(b, 10, 64); err != nil || sealed == 0 {
			return 0, 0, false
		}
	}
	return named, sealed, true
}

// Log is one append-only segmented log. Seqs are chosen by the caller and must increase.
type Log struct {
	fs  FS
	dir string
	opt LogOptions

	mu        sync.Mutex
	segs      []segment
	active    File // appends to the last segment; nil until the first rotate
	last      uint64
	dirty     bool
	trim      Trim
	hasTrim   bool
	retainErr error
	err       error // sticky: a failed rollback leaves the tail in an unknown state
	closed    bool
	buf       []byte
}

// OpenLog opens or creates the log in dir and recovers it: records up to the last valid CRC are
// kept, a torn tail is truncated, and a record that fails mid-file ends its segment there.
func OpenLog(dir string, opt LogOptions) (*Log, RecoverReport, error) {
	if opt.FS == nil {
		opt.FS = OS
	}
	if opt.SegmentSize <= 0 {
		opt.SegmentSize = DefaultSegmentSize
	}
	l := &Log{fs: opt.FS, dir: dir, opt: opt}
	var rep RecoverReport
	if err := l.fs.MkdirAll(dir, dirPerm); err != nil {
		return nil, rep, err
	}
	l.trim, l.hasTrim = l.readTrim()
	names, err := l.segmentNames()
	if err != nil {
		return nil, rep, err
	}
	dirChanged := false
	for i, name := range names {
		seg, r, err := l.scan(name, i == len(names)-1)
		if err != nil {
			return nil, rep, err
		}
		if r.TruncatedBytes > 0 || r.Corrupt {
			dirChanged = true
		}
		rep.TruncatedBytes += r.TruncatedBytes
		if seg.size == 0 {
			// A sealed segment is never empty, so an empty one before the last lost its records.
			rep.Corrupt = rep.Corrupt || r.Corrupt || i < len(names)-1 || seg.sealed != 0
			dirChanged = true
			if err := l.fs.Remove(filepath.Join(dir, name)); err != nil {
				return nil, rep, err
			}
			continue
		}
		rep.Corrupt = rep.Corrupt || r.Corrupt
		l.segs = append(l.segs, seg)
		l.last = seg.last
	}
	if dirChanged || rep.TruncatedBytes > 0 {
		if err := l.fs.SyncDir(dir); err != nil {
			return nil, rep, err
		}
	}
	// Finish a retention pass cut short by a crash between the trim write and the deletes.
	for l.hasTrim && len(l.segs) > 0 && l.segs[0].last <= l.trim.To {
		if err := l.fs.Remove(filepath.Join(dir, l.segs[0].name())); err != nil {
			return nil, rep, err
		}
		l.segs = l.segs[1:]
	}
	if n := len(l.segs); n > 0 && l.segs[n-1].sealed == 0 {
		f, err := l.fs.OpenFile(filepath.Join(dir, l.segs[n-1].name()), os.O_WRONLY|os.O_APPEND, filePerm)
		if err != nil {
			return nil, rep, err
		}
		l.active = f
	}
	return l, rep, nil
}

func (l *Log) segmentNames() ([]string, error) {
	ents, err := l.fs.ReadDir(l.dir)
	if err != nil {
		return nil, err
	}
	var names []string
	for _, e := range ents {
		n := e.Name()
		if _, _, ok := parseSegName(n); ok {
			names = append(names, n)
		} else if n == trimFile+".tmp" {
			if err := l.fs.Remove(filepath.Join(l.dir, n)); err != nil {
				return nil, err
			}
		}
	}
	sort.Strings(names) // zero-padded first seq leads, so lexical order is seq order
	return names, nil
}

// scan validates one segment and truncates it at the first bad record. A bad record at the very
// end of the last segment is a torn tail; anywhere else it is corruption.
func (l *Log) scan(name string, isLast bool) (segment, RecoverReport, error) {
	named, sealed, _ := parseSegName(name)
	seg := segment{named: named, sealed: sealed}
	var rep RecoverReport
	path := filepath.Join(l.dir, name)
	st, err := l.fs.Stat(path)
	if err != nil {
		return seg, rep, err
	}
	f, err := l.fs.OpenFile(path, os.O_RDWR, filePerm)
	if err != nil {
		return seg, rep, err
	}
	size := st.Size()
	br := bufio.NewReaderSize(f, 64<<10)
	var off int64
	prev := l.last
	for {
		rec, n, err := decodeRecord(br, size-off)
		if errors.Is(err, io.EOF) {
			break
		}
		if err == nil && rec.Seq <= prev {
			err, n = errBad, 0
		}
		if err != nil {
			if !errors.Is(err, errTorn) && !errors.Is(err, errBad) {
				return seg, rep, errors.Join(err, f.Close())
			}
			torn := errors.Is(err, errTorn) || (n > 0 && off+n >= size)
			rep.Corrupt = !isLast || sealed != 0 || !torn
			rep.TruncatedBytes = size - off
			if err := f.Truncate(off); err != nil {
				return seg, rep, errors.Join(err, f.Close())
			}
			if err := f.Sync(); err != nil {
				return seg, rep, errors.Join(err, f.Close())
			}
			size = off
			break
		}
		if seg.first == 0 {
			seg.first = rec.Seq
		}
		seg.last, prev = rec.Seq, rec.Seq
		off += n
	}
	seg.size = size
	if err := f.Close(); err != nil {
		return seg, rep, err
	}
	if sealed != 0 && seg.size > 0 && seg.last != sealed {
		// Cut at a record boundary: the seal still names the old last seq.
		rep.Corrupt = true
		seg.sealed = seg.last
		return seg, rep, l.fs.Rename(path, filepath.Join(l.dir, seg.name()))
	}
	return seg, rep, nil
}

// Append writes one record. Seqs must exceed every earlier seq. On a write error the partial
// record is truncated away, so the call can be retried with the same record.
func (l *Log) Append(r Record) error {
	if len(r.Payload) > MaxPayload {
		return ErrTooLarge
	}
	if !r.Kind.valid() || r.Seq == 0 {
		return ErrSeq
	}
	l.mu.Lock()
	defer l.mu.Unlock()
	switch {
	case l.closed:
		return ErrClosed
	case l.err != nil:
		return l.err
	case r.Seq <= l.last:
		return ErrSeq
	}
	l.buf = appendRecord(l.buf[:0], r)
	rotated := false
	if l.active == nil || (l.tail().size > 0 && l.tail().size+int64(len(l.buf)) > l.opt.SegmentSize) {
		if err := l.rotate(r.Seq); err != nil {
			return err
		}
		rotated = true
	}
	seg := l.tail()
	n, err := l.active.Write(l.buf)
	if err == nil && n < len(l.buf) {
		err = io.ErrShortWrite
	}
	if err != nil {
		if terr := l.active.Truncate(seg.size); terr != nil {
			l.err = fmt.Errorf("journal: rollback after %w: %w", err, terr)
		}
		return err
	}
	if seg.first == 0 {
		seg.first = r.Seq
	}
	seg.last, seg.size = r.Seq, seg.size+int64(n)
	l.last, l.dirty = r.Seq, true
	if rotated {
		l.retainErr = l.enforceRetention()
	}
	return nil
}

func (l *Log) tail() *segment { return &l.segs[len(l.segs)-1] }

// rotate seals the active segment and starts a new one named after seq.
func (l *Log) rotate(seq uint64) error {
	if l.active != nil {
		err := l.active.Sync()
		l.dirty = false
		if cerr := l.active.Close(); err == nil {
			err = cerr
		}
		l.active = nil
		if err != nil {
			return err
		}
	}
	if n := len(l.segs); n > 0 && l.segs[n-1].sealed == 0 && l.segs[n-1].last != 0 {
		t := l.tail()
		old := filepath.Join(l.dir, t.name())
		t.sealed = t.last
		if err := l.fs.Rename(old, filepath.Join(l.dir, t.name())); err != nil {
			t.sealed = 0
			return err
		}
	}
	next := segment{named: seq}
	f, err := l.fs.OpenFile(filepath.Join(l.dir, next.name()), os.O_WRONLY|os.O_APPEND|os.O_CREATE, filePerm)
	if err != nil {
		return err
	}
	if err := l.fs.SyncDir(l.dir); err != nil {
		return errors.Join(err, f.Close())
	}
	l.active = f
	l.segs = append(l.segs, next)
	return nil
}

// enforceRetention deletes the oldest whole segments while the rest still holds Retain bytes.
// The trim record is durable before any delete, so a reader never misses the loss.
func (l *Log) enforceRetention() error {
	if l.opt.Retain <= 0 {
		return nil
	}
	var total int64
	for _, s := range l.segs {
		total += s.size
	}
	cut := 0
	for cut < len(l.segs)-1 && total-l.segs[cut].size >= l.opt.Retain {
		total -= l.segs[cut].size
		cut++
	}
	if cut == 0 {
		return nil
	}
	t := Trim{From: l.segs[0].first, To: l.segs[cut-1].last}
	if l.hasTrim {
		t.From = l.trim.From
	}
	if err := l.writeTrim(t); err != nil {
		return err
	}
	l.trim, l.hasTrim = t, true
	for cut > 0 {
		if err := l.fs.Remove(filepath.Join(l.dir, l.segs[0].name())); err != nil {
			return err
		}
		l.segs = l.segs[1:]
		cut--
	}
	return l.fs.SyncDir(l.dir)
}

func (l *Log) writeTrim(t Trim) error {
	b := binary.BigEndian.AppendUint64(nil, t.From)
	b = binary.BigEndian.AppendUint64(b, t.To)
	b = binary.BigEndian.AppendUint32(b, crc32.Checksum(b, castagnoli))
	tmp := filepath.Join(l.dir, trimFile+".tmp")
	f, err := l.fs.OpenFile(tmp, os.O_WRONLY|os.O_CREATE|os.O_TRUNC, filePerm)
	if err != nil {
		return err
	}
	_, err = f.Write(b)
	if err == nil {
		err = f.Sync()
	}
	if err = errors.Join(err, f.Close()); err != nil {
		return err
	}
	if err := l.fs.Rename(tmp, filepath.Join(l.dir, trimFile)); err != nil {
		return err
	}
	return l.fs.SyncDir(l.dir)
}

func (l *Log) readTrim() (Trim, bool) {
	f, err := l.fs.OpenFile(filepath.Join(l.dir, trimFile), os.O_RDONLY, 0)
	if err != nil {
		return Trim{}, false
	}
	b, err := io.ReadAll(io.LimitReader(f, 64))
	if cerr := f.Close(); err != nil || cerr != nil || len(b) != 20 ||
		crc32.Checksum(b[:16], castagnoli) != binary.BigEndian.Uint32(b[16:]) {
		return Trim{}, false
	}
	return Trim{From: binary.BigEndian.Uint64(b), To: binary.BigEndian.Uint64(b[8:])}, true
}

// Sync fsyncs the active segment if it holds unsynced records. It also reports an earlier
// retention failure once.
func (l *Log) Sync() error {
	l.mu.Lock()
	defer l.mu.Unlock()
	if l.closed {
		return ErrClosed
	}
	var err error
	if l.dirty && l.active != nil {
		if err = l.active.Sync(); err == nil {
			l.dirty = false
		}
	}
	if err == nil {
		err, l.retainErr = l.retainErr, nil
	}
	return err
}

// LastSeq is the seq of the newest record, 0 when empty.
func (l *Log) LastSeq() uint64 {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.last
}

// Close syncs and closes the log.
func (l *Log) Close() error {
	l.mu.Lock()
	defer l.mu.Unlock()
	if l.closed {
		return nil
	}
	l.closed = true
	if l.active == nil {
		return nil
	}
	err := l.active.Sync()
	return errors.Join(err, l.active.Close())
}

// logReader streams one log's records with seq >= from, as of its creation.
type logReader struct {
	fs    FS
	dir   string
	segs  []segment // sizes are the committed limits at snapshot time
	files map[int]File
	idx   int
	cur   File
	br    *bufio.Reader
	off   int64
	from  uint64
	trim  Trim
	hasT  bool
}

// reader snapshots the log. With eager set it opens every needed segment now, so a retention
// delete after the snapshot cannot remove a file the reader is about to use.
func (l *Log) reader(from uint64, eager bool) (*logReader, error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	if l.closed {
		return nil, ErrClosed
	}
	r := &logReader{fs: l.fs, dir: l.dir, from: from, trim: l.trim, hasT: l.hasTrim, files: map[int]File{}}
	for _, s := range l.segs {
		if s.last != 0 && s.last < from {
			continue
		}
		r.segs = append(r.segs, s)
	}
	if eager {
		for i, s := range r.segs {
			f, err := l.fs.OpenFile(filepath.Join(l.dir, s.name()), os.O_RDONLY, 0)
			if err != nil {
				if errors.Is(err, fs.ErrNotExist) {
					continue
				}
				_ = r.Close()
				return nil, err
			}
			r.files[i] = f
		}
	}
	return r, nil
}

// Next returns the next record, or io.EOF at the end of the snapshot. A segment that ends on a
// bad record ends there; recover already truncated such segments, so this is the live tail.
func (r *logReader) Next() (Record, error) {
	for r.idx < len(r.segs) {
		if r.br == nil {
			f, ok := r.files[r.idx]
			if !ok {
				var err error
				f, err = r.openSeg(r.segs[r.idx])
				if err != nil {
					return Record{}, err
				}
				if f == nil {
					r.idx++
					continue
				}
			}
			delete(r.files, r.idx)
			r.cur, r.br, r.off = f, bufio.NewReaderSize(f, 64<<10), 0
		}
		rec, n, err := decodeRecord(r.br, r.segs[r.idx].size-r.off)
		if err != nil {
			if !errors.Is(err, io.EOF) && !errors.Is(err, errTorn) && !errors.Is(err, errBad) {
				return Record{}, err
			}
			if err := r.cur.Close(); err != nil {
				return Record{}, err
			}
			r.cur, r.br = nil, nil
			r.idx++
			continue
		}
		r.off += n
		if rec.Seq >= r.from {
			return rec, nil
		}
	}
	return Record{}, io.EOF
}

// Close releases every open file.
func (r *logReader) Close() error {
	var err error
	if r.cur != nil {
		err = r.cur.Close()
		r.cur, r.br = nil, nil
	}
	for i, f := range r.files {
		err = errors.Join(err, f.Close())
		delete(r.files, i)
	}
	r.idx = len(r.segs)
	return err
}

func (l *Log) trimmed() (Trim, bool) {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.trim, l.hasTrim
}

// openSeg opens a segment by name. A seal rename after the snapshot changes the name, so on a
// miss it looks the segment up by its leading seq; nil means retention deleted it.
func (r *logReader) openSeg(sg segment) (File, error) {
	f, err := r.fs.OpenFile(filepath.Join(r.dir, sg.name()), os.O_RDONLY, 0)
	if !errors.Is(err, fs.ErrNotExist) {
		return f, err
	}
	ents, err := r.fs.ReadDir(r.dir)
	if err != nil {
		return nil, err
	}
	for _, e := range ents {
		if named, _, ok := parseSegName(e.Name()); ok && named == sg.named {
			f, err := r.fs.OpenFile(filepath.Join(r.dir, e.Name()), os.O_RDONLY, 0)
			if errors.Is(err, fs.ErrNotExist) {
				return nil, nil
			}
			return f, err
		}
	}
	return nil, nil
}
