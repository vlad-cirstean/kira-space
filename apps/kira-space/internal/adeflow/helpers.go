package adeflow

import (
	"fmt"
	"regexp"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/internal/configfs"
)

// ErrInvalid marks a caller mistake (bad file name, invalid file); maps to E_BAD_REQUEST.
var ErrInvalid = configfs.ErrInvalid

// ErrConflict marks a save built on since-changed file text; maps to E_CONFLICT.
var ErrConflict = configfs.ErrConflict

func invalidf(format string, args ...any) error {
	return fmt.Errorf("%w: %s", ErrInvalid, fmt.Sprintf(format, args...))
}

const (
	maxStem = 60
)

var slugStrip = regexp.MustCompile(`[^a-z0-9]+`)

func slug(s, fallback string) string {
	out := strings.Trim(slugStrip.ReplaceAllString(strings.ToLower(s), "-"), "-")
	if len(out) > 60 {
		out = strings.Trim(out[:60], "-")
	}
	if out == "" {
		return fallback
	}
	return out
}

func stemWithSuffix(base string, n int) string {
	if n < 2 {
		return base
	}
	suffix := "-" + strconv.Itoa(n)
	if len(base)+len(suffix) > maxStem {
		base = strings.Trim(base[:maxStem-len(suffix)], "-")
	}
	return base + suffix
}

// freeStem returns base, else base-2, base-3 ... capped at maxStem, for the first stem free.
func freeStem(base string, taken func(stem string) bool) string {
	for n := 1; ; n++ {
		if s := stemWithSuffix(base, n); !taken(s) {
			return s
		}
	}
}
