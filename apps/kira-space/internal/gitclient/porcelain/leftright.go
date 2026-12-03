package porcelain

import (
	"fmt"
	"strconv"
	"strings"
)

// ParseLeftRightCount parses rev-list --left-right's "<left>\t<right>" line; left counts commits
// only on the first side.
func ParseLeftRightCount(stdout []byte) (left, right int, err error) {
	line := strings.TrimSpace(string(stdout))
	parts := strings.Split(line, "\t")
	if len(parts) != 2 {
		return 0, 0, fmt.Errorf("porcelain: left-right count %q has %d fields, want 2", line, len(parts))
	}
	left, err = strconv.Atoi(parts[0])
	if err != nil {
		return 0, 0, fmt.Errorf("porcelain: left-right count: left: %w", err)
	}
	right, err = strconv.Atoi(parts[1])
	if err != nil {
		return 0, 0, fmt.Errorf("porcelain: left-right count: right: %w", err)
	}
	return left, right, nil
}
