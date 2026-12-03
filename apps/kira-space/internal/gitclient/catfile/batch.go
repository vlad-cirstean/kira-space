package catfile

import (
	"bufio"
	"errors"
	"fmt"
	"io"
	"strconv"
	"strings"
)

// ObjectInfo is one found `cat-file --batch[-check]` header.
type ObjectInfo struct {
	OID  string
	Type string
	Size int64
}

// ErrMissing is the outcome for a revision git could not resolve: a normal answer, not a process
// failure.
var ErrMissing = errors.New("catfile: object missing")

// readHeader reads one header line and reports found; non-found is detected by suffix (`missing`,
// `ambiguous`), as a `<rev>:<path>` echo can contain spaces.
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

// readContent reads n bytes of object content plus the trailing LF `--batch` frames.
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
