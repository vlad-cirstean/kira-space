package page

import (
	"unicode/utf8"
)

// columnScratch gathers one column's rows and copies exact-sized buffers at finish(); reverse order
// is applied there.
type columnScratch struct {
	buffer        []byte
	used          int
	rowStart      []int
	isNullRow     []bool
	truncatedRows map[int]struct{}
	binaryRows    map[int]struct{}
}

func newColumnScratch() *columnScratch {
	return &columnScratch{buffer: make([]byte, 256), rowStart: []int{0}}
}

func (s *columnScratch) grow(extra int) {
	if s.used+extra <= len(s.buffer) {
		return
	}
	size := len(s.buffer) * 2
	for size < s.used+extra {
		size *= 2
	}
	next := make([]byte, size)
	copy(next, s.buffer[:s.used])
	s.buffer = next
}

// truncateUTF8ToBoundary cuts b at maxBytes on a rune boundary so no split rune renders U+FFFD;
// RuneStart backs off at most 3 bytes, unlike DecodeLastRune.
func truncateUTF8ToBoundary(b []byte, maxBytes int) []byte {
	if len(b) <= maxBytes {
		return b
	}
	// b[end] is the first excluded byte; a continuation byte there means the cut split b[end-1]'s
	// rune.
	end := maxBytes
	for i := 0; i < utf8.UTFMax-1 && end > 0 && !utf8.RuneStart(b[end]); i++ {
		end--
	}
	return b[:end]
}

// markBinary flags row's text as base64 of non-UTF-8 bytes.
func (s *columnScratch) markBinary(row int) {
	if s.binaryRows == nil {
		s.binaryRows = make(map[int]struct{})
	}
	s.binaryRows[row] = struct{}{}
}

// appendValue appends one row's value, nil for NULL; reports truncation.
func (s *columnScratch) appendValue(value *string, row int, maxBytes int) bool {
	if value == nil {
		s.isNullRow = append(s.isNullRow, true)
		s.rowStart = append(s.rowStart, s.used)
		return false
	}
	s.isNullRow = append(s.isNullRow, false)
	b := []byte(*value)
	truncated := false
	if len(b) > maxBytes {
		b = truncateUTF8ToBoundary(b, maxBytes)
		if s.truncatedRows == nil {
			s.truncatedRows = make(map[int]struct{})
		}
		s.truncatedRows[row] = struct{}{}
		truncated = true
	}
	s.grow(len(b))
	copy(s.buffer[s.used:], b)
	s.used += len(b)
	s.rowStart = append(s.rowStart, s.used)
	return truncated
}

func (s *columnScratch) finish(rowCount int, reversed bool) Chunk {
	nulls := make([]byte, bitsetBytes(rowCount))
	offsets := make([]uint32, rowCount+1)
	data := make([]byte, s.used)
	// Explicitly non-nil: the FlatBuffers `truncated` vector is required, and an omitted field
	// decodes as `null` in TypeScript.
	truncated := make([]uint32, 0, len(s.truncatedRows))
	var binary []uint32

	cursor := 0
	for newRow := 0; newRow < rowCount; newRow++ {
		oldRow := newRow
		if reversed {
			oldRow = rowCount - 1 - newRow
		}
		start := s.rowStart[oldRow]
		end := s.rowStart[oldRow+1]
		length := end - start
		if length > 0 {
			copy(data[cursor:], s.buffer[start:end])
		}
		cursor += length
		offsets[newRow+1] = uint32(cursor)
		if s.isNullRow[oldRow] {
			nulls[newRow>>3] |= 1 << (newRow & 7)
		}
		if _, ok := s.truncatedRows[oldRow]; ok {
			truncated = append(truncated, uint32(newRow))
		}
		if _, ok := s.binaryRows[oldRow]; ok {
			binary = append(binary, uint32(newRow))
		}
	}
	// truncatedRows is already sorted: the loop runs newRow ascending.
	return Chunk{Data: data, Offsets: offsets, Nulls: nulls, Truncated: truncated, Binary: binary}
}
