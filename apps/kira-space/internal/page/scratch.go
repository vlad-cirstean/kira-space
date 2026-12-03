package page

import (
	"unicode/utf8"
)

// columnScratch accumulates one column's rows into growable scratch and copies into exactly-sized buffers at finish(), page.ts's
// ColumnScratch field for field. Reverse order is applied inside finish() by choosing the copy order; rowStart addresses every row.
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

// truncateUTF8ToBoundary cuts b at maxBytes on a rune boundary: a split rune makes the renderer's decoder emit U+FFFD. Bytes resembling a
// lead byte without completing one (Latin-1's 0xE0-0xFF letters) made DecodeLastRune back off a byte at a time through the whole run,
// clipping far below the limit; utf8.RuneStart mirrors page.ts's continuation-byte check, so the loop backs off at most 3 bytes.
func truncateUTF8ToBoundary(b []byte, maxBytes int) []byte {
	if len(b) <= maxBytes {
		return b
	}
	// Mirrors page.ts's `while (end > 0 && (bytes[end] & 0xc0) === 0x80) end--`: the byte checked is b[end], the first EXCLUDED one; a
	// continuation byte there means the cut split b[end-1]'s rune, so back off one more.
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

// appendValue appends one row's value (nil for NULL) and reports whether it was truncated.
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
	// Explicitly non-nil: the FlatBuffers `truncated` vector is (required) and must be written even at length zero, as an omitted field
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
	// truncatedRows iterates the map above in newRow order already (the loop runs newRow ascending), so the result is sorted.
	return Chunk{Data: data, Offsets: offsets, Nulls: nulls, Truncated: truncated, Binary: binary}
}
