package preconnect

import "strings"

// stderrTailMax mirrors preconnect.ts's STDERR_TAIL_MAX.
const stderrTailMax = 200

// tailTracker ports preconnect.ts's makeTailTracker. Pipe chunks never align with newlines; carry holds only the unterminated remainder
// after the last newline, kept apart from last so a completed line is not reused as a prefix of the next chunk. The zero value is ready.
type tailTracker struct {
	carry string
	last  string
}

// push appends chunk to the tail. A sidecar whose stderr has no newline for long (a bare '\r' progress bar: curl, rsync, docker pull)
// would grow carry without bound, so capCarry trims it after every push: value() never returns more than t.last[:stderrTailMax].
// A chunk with no '\r' or '\n' skips splitLines' ReplaceAll/Split.
func (t *tailTracker) push(chunk string) {
	if !strings.ContainsAny(chunk, "\r\n") {
		t.carry += chunk
		if strings.TrimSpace(t.carry) != "" {
			t.last = t.carry
		}
		t.capCarry()
		return
	}
	lines := splitLines(t.carry + chunk)
	t.carry = lines[len(lines)-1]
	for _, line := range lines[:len(lines)-1] {
		if strings.TrimSpace(line) != "" {
			t.last = line
		}
	}
	if strings.TrimSpace(t.carry) != "" {
		t.last = t.carry
	}
	t.capCarry()
}

// capCarry bounds carry to stderrTailMax bytes, keeping the first ones (not the last) to match value()'s prefix truncation of whatever
// carry becomes `last`; a size cap with no behavioural change.
func (t *tailTracker) capCarry() {
	if len(t.carry) > stderrTailMax {
		t.carry = t.carry[:stderrTailMax]
	}
}

func (t *tailTracker) value() string {
	if len(t.last) > stderrTailMax {
		return t.last[:stderrTailMax]
	}
	return t.last
}

// splitLines mirrors JS's `.split(/\r?\n/)`.
func splitLines(s string) []string {
	return strings.Split(strings.ReplaceAll(s, "\r\n", "\n"), "\n")
}
