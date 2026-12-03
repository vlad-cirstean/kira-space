package preconnect

import "strings"

// stderrTailMax is the byte cap of the kept stderr tail.
const stderrTailMax = 200

// tailTracker tracks a pipe tail whose chunks never align with newlines: carry holds the
// unterminated remainder, apart from last; the zero value is ready.
type tailTracker struct {
	carry string
	last  string
}

// push appends chunk to the tail; capCarry trims after every push so a newline-free stderr (curl's
// bare '\r' bar) cannot grow carry unbounded.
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

// capCarry bounds carry to stderrTailMax bytes, keeping the first ones to match value()'s prefix
// truncation; no behavioural change.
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
