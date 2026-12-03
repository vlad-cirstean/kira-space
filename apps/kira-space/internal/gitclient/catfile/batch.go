package catfile

import (
	"bufio"
	"errors"
	"fmt"
	"io"
	"strconv"
	"strings"
)

// ObjectInfo is one found `cat-file --batch[-check]` response header.
type ObjectInfo struct {
	OID  string
	Type string
	Size int64
}

// ErrMissing is the outcome for a revision git could not resolve — a normal, expected answer, not
// a process failure.
var ErrMissing = errors.New("catfile: object missing")

// readHeader reads one header line and reports found. Non-found is detected by the line's suffix
// (`missing`, `ambiguous`), not field count: git echoes the input verbatim first, and a `<rev>:<path>`
// input can contain spaces.
func readHeader(r *bufio.Reader) (ObjectInfo, bool, error) {
	line, err := r.ReadString('\n')
	if err != nil {
		return ObjectInfo{}, false, err
	}
	line = strings.TrimSuffix(line, "\n")
	if strings.HasSuffix(line, " missing") || strings.HasSuffix(line, " ambiguous") {
		return ObjectInfo{}, false, nil
	}
	fields := strings.SplitN(line, " ", 3)
	if len(fields) != 3 {
		return ObjectInfo{}, false, fmt.Errorf("catfile: unrecognised batch header %q", line)
	}
	size, err := strconv.ParseInt(fields[2], 10, 64)
	if err != nil {
		return ObjectInfo{}, false, fmt.Errorf("catfile: unrecognised size in header %q: %w", line, err)
	}
	return ObjectInfo{OID: fields[0], Type: fields[1], Size: size}, true, nil
}

// readContent reads exactly n bytes of object content plus the protocol's own trailing LF —
// `--batch`'s framing after a found header (catFile.ts's own two-phase state machine, ported).
func readContent(r *bufio.Reader, n int64) ([]byte, error) {
	buf := make([]byte, n)
	if _, err := io.ReadFull(r, buf); err != nil {
		return nil, err
	}
	var trailer [1]byte
	if _, err := io.ReadFull(r, trailer[:]); err != nil {
		return nil, err
	}
	if trailer[0] != '\n' {
		return nil, fmt.Errorf("catfile: expected a trailing LF after %d content bytes, got %q", n, trailer[0])
	}
	return buf, nil
}
