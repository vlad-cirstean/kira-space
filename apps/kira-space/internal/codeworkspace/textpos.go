package codeworkspace

import "unicode/utf8"

// LineIndex converts Monaco's 1-based line and UTF-16 column to codegraph's 0-based row and byte
// column. Rules: (1) lines split on '\n' only; (2) a rune is one UTF-16 unit up to U+FFFF, two
// above, and a column inside a pair clamps to its first byte; (3) an invalid byte is one unit; (4)
// a tab is one unit; (5) out-of-range input clamps, never errors. Positions use the file on disk
// now, so a hover during watcher drift can be a line off.
type LineIndex struct {
	data   []byte
	starts []int
}

func NewLineIndex(data []byte) *LineIndex {
	starts := make([]int, 1, 16)
	starts[0] = 0
	for i, b := range data {
		if b == '\n' {
			starts = append(starts, i+1)
		}
	}
	return &LineIndex{data: data, starts: starts}
}

func (li *LineIndex) LineCount() int { return len(li.starts) }

func (li *LineIndex) lineBounds(row int) (start, end int) {
	start = li.starts[row]
	if row+1 < len(li.starts) {
		end = li.starts[row+1] - 1 // exclude the '\n' itself
	} else {
		end = len(li.data)
	}
	if end > start && li.data[end-1] == '\r' {
		end-- // exclude a CRLF line's own '\r' too.
	}
	if end < start {
		end = start
	}
	return start, end
}

// ByteOffset maps Monaco's 1-based line and UTF-16 column to a byte offset, clamping out-of-range
// input (rule 5).
func (li *LineIndex) ByteOffset(line, column int) int {
	row := line - 1
	if row < 0 {
		row = 0
	}
	if row >= li.LineCount() {
		row = li.LineCount() - 1
	}
	if column < 1 {
		column = 1
	}
	start, end := li.lineBounds(row)

	units := 1 // Monaco's column is 1-based; units counts code units consumed so far, starting at 1.
	off := start
	for off < end {
		if units >= column {
			return off
		}
		r, size := utf8.DecodeRune(li.data[off:end])
		if r == utf8.RuneError && size <= 1 {
			units++ // rule 3: one invalid byte, one UTF-16 unit.
			off++
			continue
		}
		if r > 0xFFFF {
			units += 2 // rule 2: a surrogate pair.
		} else {
			units++
		}
		if units > column {
			return off
		}
		off += size
	}
	return end
}

// Position maps codegraph's 0-based row and byte column to Monaco's 1-based line and UTF-16 column,
// clamping out-of-range input (rule 5).
func (li *LineIndex) Position(row, byteColumn int) (line, column int) {
	if row < 0 {
		row = 0
	}
	if row >= li.LineCount() {
		row = li.LineCount() - 1
	}
	start, end := li.lineBounds(row)
	if byteColumn < 0 {
		byteColumn = 0
	}
	target := start + byteColumn
	if target > end {
		target = end
	}
	return row + 1, utf16Units(li.data[start:target]) + 1
}

// utf16Units counts the UTF-16 code units b encodes to, shared with the search scanner.
func utf16Units(b []byte) int {
	units := 0
	off := 0
	for off < len(b) {
		r, size := utf8.DecodeRune(b[off:])
		if r == utf8.RuneError && size <= 1 {
			units++ // rule 3: one invalid byte, one UTF-16 unit.
			off++
			continue
		}
		if r > 0xFFFF {
			units += 2 // rule 2: a surrogate pair.
		} else {
			units++
		}
		off += size
	}
	return units
}
