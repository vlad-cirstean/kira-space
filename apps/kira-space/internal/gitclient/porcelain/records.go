package porcelain

import (
	"bytes"
	"errors"
)

// fieldDelim is `%x1f`, used only where the hostile field is provably last (StashFormat's %gs), so SplitLimitedFields' absorb-the-last-field keeps a literal 0x1f safe.
// LogFormat, ScanFormat, RefsFormat and TagRefsFormat use NUL: author, committer and tagger names can carry 0x1f.
const fieldDelim = 0x1f

// maxRemainderBytes bounds unterminated data RecordSplitter buffers across Push calls, so a killed or crashed process cannot grow it
// without limit. It sits far above any plausible single record.
const maxRemainderBytes = 64 << 20

// ErrRecordTooLarge is returned by Push when an unterminated record exceeds maxRemainderBytes: a defensive cap git output never approaches.
var ErrRecordTooLarge = errors.New("porcelain: an unterminated record exceeded the remainder cap")

// RecordSplitter splits delimiter-terminated output across arbitrarily sized chunks. Push returns fresh
// copies, never slices of the chunk or internal buffer, both of which may be reused.
type RecordSplitter struct {
	delim     byte
	remainder []byte
}

// NewRecordSplitter constructs a splitter over delim (git's `-z` NUL for every caller today).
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

// Flush returns the bytes remaining un-terminated and clears the buffer. A complete `-z` stream leaves nothing;
// a process killed mid-write can leave a partial record, which Flush surfaces rather than drops.
func (s *RecordSplitter) Flush() []byte {
	if len(s.remainder) == 0 {
		return nil
	}
	rest := s.remainder
	s.remainder = nil
	return rest
}

// FieldGrouper batches a flat NUL-delimited field stream into fixed-size records. git cannot put a NUL in any field value, so NUL is the one
// delimiter safe in a non-last position, unlike 0x1f, which a hostile author/committer/tagger name or email can carry.
type FieldGrouper struct {
	fieldCount int
	pending    [][]byte
}

// NewFieldGrouper constructs a grouper over fieldCount (FieldCount/ScanFieldCount for every caller today).
func NewFieldGrouper(fieldCount int) *FieldGrouper {
	return &FieldGrouper{fieldCount: fieldCount}
}

// Push appends newFields (each token is one field, as RecordSplitter(0).Push returns them) and returns every complete
// fieldCount-sized group now available, oldest first.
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

// Flush returns the ungrouped fields and clears the buffer; non-empty only on a protocol violation (a stream ending mid-record).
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
