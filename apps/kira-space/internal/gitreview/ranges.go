package gitreview

import "sort"

// LineRange is a 1-based, inclusive line range, the wire shape and the coordinates of every
// review_range row.
type LineRange struct {
	Start int `json:"start"`
	End   int `json:"end"`
}

// Normalize sorts ranges and merges overlapping or touching pairs; a range with End < Start is
// dropped, as callers never make one.
func Normalize(ranges []LineRange) []LineRange {
	clean := make([]LineRange, 0, len(ranges))
	for _, r := range ranges {
		if r.End >= r.Start {
			clean = append(clean, r)
		}
	}
	if len(clean) == 0 {
		return nil
	}
	sort.Slice(clean, func(i, j int) bool { return clean[i].Start < clean[j].Start })
	out := []LineRange{clean[0]}
	for _, r := range clean[1:] {
		last := &out[len(out)-1]
		if r.Start <= last.End+1 { // touching (adjacent) or overlapping — one merged span
			if r.End > last.End {
				last.End = r.End
			}
			continue
		}
		out = append(out, r)
	}
	return out
}

// Union returns the normalized union of a and b.
func Union(a, b []LineRange) []LineRange {
	combined := make([]LineRange, 0, len(a)+len(b))
	combined = append(combined, a...)
	combined = append(combined, b...)
	return Normalize(combined)
}

// Subtract returns a's lines minus b's; b is normalized internally.
func Subtract(a, b []LineRange) []LineRange {
	bn := Normalize(b)
	var out []LineRange
	for _, ar := range Normalize(a) {
		cur := ar
		for _, br := range bn {
			if cur.Start > cur.End {
				break // fully consumed by an earlier br
			}
			if br.End < cur.Start || br.Start > cur.End {
				continue // no overlap with what remains of cur
			}
			if br.Start > cur.Start {
				out = append(out, LineRange{Start: cur.Start, End: br.Start - 1})
			}
			if br.End < cur.End {
				cur.Start = br.End + 1
			} else {
				cur.Start = cur.End + 1 // consumed through (at least) cur.End
			}
		}
		if cur.Start <= cur.End {
			out = append(out, cur)
		}
	}
	return Normalize(out)
}

// Intersect returns a ∩ b, normalized.
func Intersect(a, b []LineRange) []LineRange {
	return Subtract(a, Subtract(a, b))
}

// Expand turns the "full" state into [1..N], needed only to unmark part of a fully-reviewed file;
// lineCount <= 0 expands to nothing.
func Expand(lineCount int) []LineRange {
	if lineCount <= 0 {
		return nil
	}
	return []LineRange{{Start: 1, End: lineCount}}
}

// CountLines sums the normalized line count of ranges, never on the wire.
func CountLines(ranges []LineRange) int {
	total := 0
	for _, r := range Normalize(ranges) {
		total += r.End - r.Start + 1
	}
	return total
}
