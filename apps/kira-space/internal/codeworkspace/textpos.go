package codeworkspace

import "unicode/utf8"

// LineIndex converts Monaco's 1-based line and UTF-16 column to the 0-based row and byte column codegraph
// and codeindex use. Rules: lines split on '\n' only (a '\r' stays in the line; Monaco's content excludes
// the EOL); one UTF-16 unit per rune <= U+FFFF, two above, and a column between a surrogate pair clamps to
// the pair's first byte; an invalid UTF-8 byte is one unit (encoding/json turns each into one U+FFFD); a
// tab is one unit; out-of-range values clamp, never error. Positions are computed against the file on disk
// now, so a hover during watcher drift can be off by a line.
type LineIndex struct {
	data   []byte
	starts []int
}

// NewLineIndex builds a LineIndex over data. starts[i] is the byte offset of line i (0-based);
// starts[0] is always 0.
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

// LineCount returns how many lines data has — always at least 1, even for an empty file.
func (li *LineIndex) LineCount() int { return len(li.starts) }

// lineBounds returns [start, end) byte offsets for 0-based row, end excluding the row's own
// trailing EOL entirely — both the '\n' and, for a CRLF line, the '\r' immediately before it.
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

// ByteOffset maps Monaco's 1-based line and 1-based UTF-16 column to an absolute byte offset,
// clamping every out-of-range input into range (rule 5) rather than erroring.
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
			// column asked for a position strictly between this rune's two UTF-16 halves — clamp
			// to the rune's own first byte (rule 2), never mid-rune.
			return off
		}
		off += size
	}
	return end
}

// Position maps codegraph's 0-based row and byte column (a byte offset from the start of the
// row) to Monaco's 1-based line and 1-based UTF-16 column, clamping out-of-range input (rule 5).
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

// utf16Units counts the UTF-16 code units b encodes to (rules 2/3 above), shared with the search scanner so
// match columns agree with LineIndex.Position.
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
