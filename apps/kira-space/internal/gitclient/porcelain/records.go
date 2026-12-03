package porcelain

import (
	"bytes"
	"errors"
)

// fieldDelim is `%x1f`, used only where the hostile field is provably last (StashFormat's %gs), so
// SplitLimitedFields' absorb-the-last-field behaviour keeps a literal 0x1f safe. LogFormat, ScanFormat,
// RefsFormat and TagRefsFormat use NUL: author, committer and tagger names can carry 0x1f and shift later
// fields.
const fieldDelim = 0x1f

// maxRemainderBytes bounds how much unterminated data RecordSplitter buffers across Push calls —
// a spawned process that is killed or crashes mid-write must not grow this buffer without limit.
// Comfortably above the largest plausible single record (a subject plus a very long decoration
// list), far below anything that would matter as a memory concern in practice.
const maxRemainderBytes = 64 << 20

// ErrRecordTooLarge is returned by Push when an unterminated record has exceeded
// maxRemainderBytes — a defensive cap, not a limit real git output ever approaches.
var ErrRecordTooLarge = errors.New("porcelain: an unterminated record exceeded the remainder cap")

// RecordSplitter splits delimiter-terminated output across arbitrarily sized chunks. Push returns fresh
// copies, never slices of the chunk or internal buffer, both of which may be reused.
type RecordSplitter struct {
	delim     byte
	remainder []byte
}

// NewRecordSplitter constructs a splitter over delim — git's own `-z` NUL (0x00) for every
// caller in this package today.
func NewRecordSplitter(delim byte) *RecordSplitter {
	return &RecordSplitter{delim: delim}
}

// Push returns every complete record, including ones begun in earlier chunks. Unreturned records stay
// queued in the remainder; keep calling Push (or Flush at the end).
func (s *RecordSplitter) Push(chunk []byte) ([][]byte, error) {
	s.remainder = append(s.remainder, chunk...)
	var records [][]byte
	for {
		i := bytes.IndexByte(s.remainder, s.delim)
		if i < 0 {
			break
		}
		rec := make([]byte, i)
		copy(rec, s.remainder[:i])
		records = append(records, rec)
		s.remainder = s.remainder[i+1:]
	}
	if len(s.remainder) > maxRemainderBytes {
		return records, ErrRecordTooLarge
	}
	return records, nil
}

// Flush returns whatever bytes remain un-terminated, clearing the splitter's own buffer. git's own
// `-z` output terminates every record including the last, so a splitter fed a complete,
// uninterrupted stream has nothing left to Flush; a process killed or crashed mid-write can leave a
// genuine partial record, which Flush surfaces rather than silently drops.
func (s *RecordSplitter) Flush() []byte {
	if len(s.remainder) == 0 {
		return nil
	}
	rest := s.remainder
	s.remainder = nil
	return rest
}

// FieldGrouper batches a flat NUL-delimited field stream into fixed-size records: git cannot put a
// literal NUL inside any field value (the one structural guarantee it makes about its own
// metadata), which is what makes NUL the only field delimiter that is safe even in a non-last
// position — unlike 0x1f, which a hostile author/committer/tagger name or email can carry.
type FieldGrouper struct {
	fieldCount int
	pending    [][]byte
}

// NewFieldGrouper constructs a grouper over fieldCount — LogFormat/ScanFormat's own FieldCount/
// ScanFieldCount for every caller in this package today.
func NewFieldGrouper(fieldCount int) *FieldGrouper {
	return &FieldGrouper{fieldCount: fieldCount}
}

// Push appends newFields (as a RecordSplitter(0) Push over the same underlying NUL-delimited
// stream returns them — each token IS one field here, not one whole record) and returns every
// complete fieldCount-sized group now available, oldest first.
func (g *FieldGrouper) Push(newFields [][]byte) [][][]byte {
	g.pending = append(g.pending, newFields...)
	var groups [][][]byte
	for len(g.pending) >= g.fieldCount {
		group := make([][]byte, g.fieldCount)
		copy(group, g.pending[:g.fieldCount])
		groups = append(groups, group)
		g.pending = g.pending[g.fieldCount:]
	}
	return groups
}

// Flush returns whatever fields remain ungrouped, clearing the grouper's own buffer — non-empty
// only on a genuine protocol violation (a stream that ended mid-record).
func (g *FieldGrouper) Flush() [][]byte {
	if len(g.pending) == 0 {
		return nil
	}
	rest := g.pending
	g.pending = nil
	return rest
}

// splitOneNULRecord splits one NUL-fielded record into fieldCount fields. raw must end with its trailing
// NUL, which lands after the last field (probed on git 2.43.0).
func splitOneNULRecord(raw []byte, fieldCount int) ([][]byte, error) {
	if len(raw) == 0 || raw[len(raw)-1] != 0 {
		return nil, errors.New("porcelain: NUL-fielded record missing its trailing NUL terminator")
	}
	fields := bytes.Split(raw[:len(raw)-1], []byte{0})
	if len(fields) != fieldCount {
		return nil, errors.New("porcelain: NUL-fielded record has the wrong field count")
	}
	return fields, nil
}

// SplitLimitedFields splits b on delim into n fields; the last absorbs the rest, delimiters included.
// Returns fewer than n only for a malformed record, so callers check the length.
func SplitLimitedFields(b []byte, delim byte, n int) [][]byte {
	if n <= 0 {
		return nil
	}
	fields := make([][]byte, 0, n)
	rest := b
	for len(fields) < n-1 {
		i := bytes.IndexByte(rest, delim)
		if i < 0 {
			break
		}
		fields = append(fields, rest[:i])
		rest = rest[i+1:]
	}
	fields = append(fields, rest)
	return fields
}
