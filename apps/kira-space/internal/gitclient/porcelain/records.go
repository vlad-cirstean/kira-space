package porcelain

import (
	"bytes"
	"errors"
)

// fieldDelim is `%x1f`, only where the hostile field is provably last (StashFormat's %gs); other
// formats use NUL, as names can carry 0x1f.
const fieldDelim = 0x1f

// maxRemainderBytes bounds unterminated data RecordSplitter buffers across Push calls, so a killed
// process cannot grow it.
const maxRemainderBytes = 64 << 20

// ErrRecordTooLarge is returned by Push when an unterminated record exceeds maxRemainderBytes.
var ErrRecordTooLarge = errors.New("porcelain: an unterminated record exceeded the remainder cap")

// RecordSplitter splits delimiter-terminated output across arbitrary chunks; Push returns fresh
// copies, as chunk and buffer are reused.
type RecordSplitter struct {
	delim     byte
	remainder []byte
}

func NewRecordSplitter(delim byte) *RecordSplitter {
	return &RecordSplitter{delim: delim}
}

// Push returns every complete record, including ones begun in earlier chunks; unreturned records
// stay queued.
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

// Flush returns the bytes left un-terminated and clears the buffer; a process killed mid-write
// leaves a partial record it surfaces.
func (s *RecordSplitter) Flush() []byte {
	if len(s.remainder) == 0 {
		return nil
	}
	rest := s.remainder
	s.remainder = nil
	return rest
}

// FieldGrouper batches a flat NUL-delimited field stream into fixed-size records; NUL is the one
// delimiter safe in a non-last position.
type FieldGrouper struct {
	fieldCount int
	pending    [][]byte
}

func NewFieldGrouper(fieldCount int) *FieldGrouper {
	return &FieldGrouper{fieldCount: fieldCount}
}

// Push appends newFields and returns every complete fieldCount-sized group now available, oldest
// first.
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

// Flush returns the ungrouped fields and clears the buffer; non-empty only on a protocol violation.
func (g *FieldGrouper) Flush() [][]byte {
	if len(g.pending) == 0 {
		return nil
	}
	rest := g.pending
	g.pending = nil
	return rest
}

// splitOneNULRecord splits one NUL-fielded record into fieldCount fields; raw ends with its
// trailing NUL.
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

// SplitLimitedFields splits b on delim into n fields, the last absorbing the rest; fewer than n
// only for a malformed record.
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
