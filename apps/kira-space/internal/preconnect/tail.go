package preconnect

import "strings"

// stderrTailMax mirrors preconnect.ts's STDERR_TAIL_MAX.
const stderrTailMax = 200

// tailTracker ports preconnect.ts's makeTailTracker. Pipe chunks never align with newlines (a line can span
// reads, several can share one). carry holds only the unterminated remainder after the last newline;
// tracking it apart from last stops a completed line from being reused as a prefix of the next chunk. The
// zero value is ready.
type tailTracker struct {
	carry string
	last  string
}

// A sidecar whose stderr has no newline for long (a bare '\r' progress bar: curl, rsync, docker pull,
// cloud-proxy CLIs) would grow carry without bound, since stderrTailMax was applied only in value().
// capCarry keeps only the first stderrTailMax bytes of carry after every push: value() never returns more
// than t.last[:stderrTailMax], so later bytes are unobservable and carry stays constant-size. A chunk with
// no '\r' or '\n' takes an early path that skips splitLines' ReplaceAll/Split.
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

// capCarry bounds carry to stderrTailMax bytes, keeping the *first* stderrTailMax bytes (not the
// last) to match value()'s own prefix truncation of whatever carry eventually becomes `last` —
// see push's own comment for why that makes this a size cap with no behavioural change.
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
