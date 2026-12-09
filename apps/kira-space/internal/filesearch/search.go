package filesearch

import (
	"bufio"
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"regexp"
	"runtime"
	"unicode/utf8"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Package filesearch searches a rooted file tree on disk: content search (Search) and base-name
// find (Find). It is a leaf: it takes a fileservice.Service, never a path, and imports no git,
// task, bridge or session code. It reads everything under the root, `.git` and `node_modules`
// included, with no ignore files and no skip list. The only skip is binary file content (a NUL in
// the first 8 KiB). Cancel and supersede belong to the caller, through ctx.

// Request is the search wire shape, with Monaco find-widget options.
type Request struct {
	Query         string `json:"query"`
	Regex         bool   `json:"regex"`
	CaseSensitive bool   `json:"caseSensitive"`
	WholeWord     bool   `json:"wholeWord"`
}

// Match is one match; Line and columns are Monaco's 1-based UTF-16 positions, Preview offsets
// are UTF-16.
type Match struct {
	Line              int    `json:"line"`
	Column            int    `json:"column"`
	EndColumn         int    `json:"endColumn"`
	Preview           string `json:"preview"`
	PreviewMatchStart int    `json:"previewMatchStart"`
	PreviewMatchEnd   int    `json:"previewMatchEnd"`
	TruncatedStart    bool   `json:"truncatedStart"`
	TruncatedEnd      bool   `json:"truncatedEnd"`
}

type FileMatches struct {
	Path      string  `json:"path"`
	Matches   []Match `json:"matches"`
	Truncated bool    `json:"truncated"` // this file hit MaxMatchesPerFile
}

type Stats struct {
	FilesScanned int  `json:"filesScanned"`
	FilesMatched int  `json:"filesMatched"`
	FilesSkipped int  `json:"filesSkipped"` // binary, tooLarge, longLine, unreadable, unsafe path
	Matches      int  `json:"matches"`
	Truncated    bool `json:"truncated"` // the run hit MaxMatches and stopped early
}

const (
	// BinarySniffBytes is how much of a file head is checked for a NUL byte; a NUL marks it binary.
	BinarySniffBytes = 8 * 1024
	// MaxFileBytes equals the viewer cap: a match the viewer cannot open is not clickable.
	MaxFileBytes = 8 * 1024 * 1024
	// maxSearchLineBytes: a longer line means minified content, so the file is skipped.
	maxSearchLineBytes = 1 * 1024 * 1024
	// MaxMatches is the whole-run cap.
	MaxMatches        = 10_000
	MaxMatchesPerFile = 500
	previewMaxBytes   = 512
	previewLeadBytes  = 64
)

// matcher finds a match on a line: bytes.Index fast path, RE2 otherwise.
type matcher interface {
	find(line []byte, from int) (start, end int, ok bool)
}

type literalMatcher struct{ pat []byte }

func (m literalMatcher) find(line []byte, from int) (start, end int, ok bool) {
	if from > len(line) {
		return 0, 0, false
	}
	idx := bytes.Index(line[from:], m.pat)
	if idx < 0 {
		return 0, 0, false
	}
	start = from + idx
	return start, start + len(m.pat), true
}

// regexMatcher uses RE2, so a user pattern cannot backtrack exponentially.
type regexMatcher struct {
	re *regexp.Regexp
	// fold is the lowered query when the request is a case-insensitive ASCII literal, else nil.
	fold []byte
}

// canMatch is false only when re certainly finds nothing: an all-ASCII line without the query,
// ASCII case folded. A non-ASCII line always goes to re, since (?i) also folds k to U+212A and s to
// U+017F.
func (m regexMatcher) canMatch(line []byte) bool {
	if m.fold == nil {
		return true
	}
	for _, c := range line {
		if c >= utf8.RuneSelf {
			return true
		}
	}
	n := len(m.fold)
	for i := 0; i+n <= len(line); i++ {
		j := 0
		for j < n && asciiLower(line[i+j]) == m.fold[j] {
			j++
		}
		if j == n {
			return true
		}
	}
	return false
}

func asciiLower(c byte) byte {
	if 'A' <= c && c <= 'Z' {
		return c + 'a' - 'A'
	}
	return c
}

func (m regexMatcher) find(line []byte, from int) (start, end int, ok bool) {
	if from > len(line) {
		return 0, 0, false
	}
	loc := m.re.FindIndex(line[from:])
	if loc == nil {
		return 0, 0, false
	}
	return from + loc[0], from + loc[1], true
}

// matchesOnLine returns up to max non-overlapping matches in order.
func matchesOnLine(m matcher, line []byte, max int) [][]int {
	if max <= 0 {
		return nil
	}
	if rm, ok := m.(regexMatcher); ok {
		if !rm.canMatch(line) {
			return nil
		}
		return rm.re.FindAllIndex(line, max)
	}
	locs := make([][]int, 0, 4)
	from := 0
	for len(locs) < max {
		start, end, ok := m.find(line, from)
		if !ok {
			break
		}
		locs = append(locs, []int{start, end})
		if end == start {
			from = start + 1 // zero-width match: advance.
		} else {
			from = end
		}
	}
	return locs
}

func isASCII(q string) bool {
	for i := range len(q) {
		if q[i] >= utf8.RuneSelf {
			return false
		}
	}
	return true
}

// newMatcher picks bytes.Index for a plain literal, else RE2.
func newMatcher(req Request) (matcher, error) {
	if req.Query == "" {
		return nil, errors.New("query is required")
	}
	if !req.Regex && !req.WholeWord && req.CaseSensitive {
		return literalMatcher{pat: []byte(req.Query)}, nil
	}
	pattern := req.Query
	if !req.Regex {
		pattern = regexp.QuoteMeta(pattern)
	}
	if req.WholeWord {
		pattern = `\b(?:` + pattern + `)\b`
	}
	if !req.CaseSensitive {
		pattern = `(?i)` + pattern
	}
	re, err := regexp.Compile(pattern)
	if err != nil {
		return nil, fmt.Errorf("invalid pattern: %w", err)
	}
	rm := regexMatcher{re: re}
	if !req.Regex && !req.WholeWord && !req.CaseSensitive && isASCII(req.Query) {
		rm.fold = bytes.Map(func(r rune) rune { return rune(asciiLower(byte(r))) }, []byte(req.Query))
	}
	return rm, nil
}

// ValidatePattern compiles the pattern without searching, so a bad regex is E_BAD_REQUEST.
func ValidatePattern(req Request) error {
	_, err := newMatcher(req)
	return err
}

// Search streams each file's matches to onFile, called from one goroutine, in the order files
// finish scanning: unordered across files (the caller groups by path). Files are read by
// runtime.NumCPU workers while the walk still runs, so the first hits arrive before the walk ends.
// The whole-run cap and ctx cancel end the walk and the workers.
func Search(ctx context.Context, files *fileservice.Service, req Request, onFile func(FileMatches)) (Stats, error) {
	stats := Stats{}

	m, err := newMatcher(req)
	if err != nil {
		return stats, fmt.Errorf("filesearch: search: %w", err)
	}

	runCtx, cancel := context.WithCancel(ctx)
	defer cancel()

	type outcome struct {
		path      string
		matches   []Match
		truncated bool
		skipped   bool
	}
	outcomes := make(chan outcome)

	var scans errgroup.Group
	scans.SetLimit(runtime.NumCPU())
	var walkErr error
	go func() {
		// Wait before closing: every worker has sent or given up by then.
		defer close(outcomes)
		walkErr = walkTree(runCtx, files, func(rel string, dir bool) error {
			if dir {
				return nil
			}
			// Go blocks while every worker is busy: the walk never runs ahead of the readers.
			scans.Go(func() error {
				matches, truncated, skipped := scanFile(files, rel, m, nil)
				select {
				case outcomes <- outcome{path: rel, matches: matches, truncated: truncated, skipped: skipped}:
				case <-runCtx.Done():
				}
				return nil
			})
			return nil
		})
		_ = scans.Wait()
	}()

	for o := range outcomes {
		if stats.Truncated || ctx.Err() != nil {
			continue // drain only: a worker's send can win over runCtx.Done() after the cap or a cancel
		}
		stats.FilesScanned++
		if o.skipped {
			stats.FilesSkipped++
			continue
		}
		if len(o.matches) == 0 {
			continue
		}
		stats.FilesMatched++
		stats.Matches += len(o.matches)
		onFile(FileMatches{Path: o.path, Matches: o.matches, Truncated: o.truncated})

		if stats.Matches >= MaxMatches && !stats.Truncated {
			// Whole-run cap: cancel, then drain in-flight outcomes so no worker blocks on send.
			stats.Truncated = true
			cancel()
		}
	}

	if stats.Truncated {
		return stats, nil
	}
	if err := ctx.Err(); err != nil {
		return stats, err
	}
	if walkErr != nil {
		return stats, fmt.Errorf("filesearch: search: %w", walkErr)
	}
	return stats, nil
}

// scanFile applies the five skip gates cheapest first; a mid-scan NUL discards collected matches.
func scanFile(files *fileservice.Service, relPath string, m matcher, buf []byte) (matches []Match, truncated bool, skipped bool) {
	// Skipped: paths outside root, directories, vanished or non-regular files, files over
	// MaxFileBytes. The regular-file check precedes open: a FIFO blocks.
	info, err := files.Stat(relPath)
	if err != nil || info.Dir || !info.Mode.IsRegular() || info.Size > MaxFileBytes {
		return nil, false, true
	}

	f, _, err := files.Open(relPath)
	if err != nil {
		return nil, false, true
	}
	defer f.Close()

	// Gate 3: a NUL in the first 8 KiB marks the file binary, as ReadFile does.
	br := bufio.NewReaderSize(io.LimitReader(f, MaxFileBytes+1), BinarySniffBytes)
	peek, _ := br.Peek(BinarySniffBytes)
	if bytes.IndexByte(peek, 0) >= 0 {
		return nil, false, true
	}

	scanner := bufio.NewScanner(br)
	scanner.Buffer(buf[:0], maxSearchLineBytes)

	line := 0
	for scanner.Scan() {
		line++
		// Rule 1 (textpos.go): strip a CRLF line's '\r' before matching and preview.
		raw := bytes.TrimSuffix(scanner.Bytes(), []byte("\r"))

		lineChecked := false
		for _, loc := range matchesOnLine(m, raw, MaxMatchesPerFile-len(matches)) {
			start, end := loc[0], loc[1]
			if !lineChecked {
				// Gate 4: a NUL here means the body is not the ASCII gate 3 saw, so the whole file
				// is dropped.
				if bytes.IndexByte(raw, 0) >= 0 {
					return nil, false, true
				}
				lineChecked = true
			}

			preview, pmStart, pmEnd, truncStart, truncEnd := buildPreview(raw, start, end)
			matches = append(matches, Match{
				Line:              line,
				Column:            utf16Units(raw[:start]) + 1,
				EndColumn:         utf16Units(raw[:end]) + 1,
				Preview:           preview,
				PreviewMatchStart: pmStart,
				PreviewMatchEnd:   pmEnd,
				TruncatedStart:    truncStart,
				TruncatedEnd:      truncEnd,
			})
		}
		if len(matches) >= MaxMatchesPerFile {
			truncated = true
			break
		}
	}
	if err := scanner.Err(); err != nil {
		// Gate 5 (bufio.ErrTooLong) and any mid-read failure skip the file whole: a partial result
		// would mislead.
		return nil, false, true
	}
	return matches, truncated, false
}

func buildPreview(line []byte, start, end int) (preview string, matchStart, matchEnd int, truncStart, truncEnd bool) {
	if len(line) <= previewMaxBytes {
		return string(line), utf16Units(line[:start]), utf16Units(line[:end]), false, false
	}

	winStart := start - previewLeadBytes
	if winStart < 0 {
		winStart = 0
	}
	winStart = prevRuneBoundary(line, winStart)
	truncStart = winStart > 0

	winEnd := winStart + previewMaxBytes
	if winEnd > len(line) {
		winEnd = len(line)
	}
	winEnd = nextRuneBoundary(line, winEnd)
	truncEnd = winEnd < len(line)

	preview = string(line[winStart:winEnd])

	clampedEnd := end
	if clampedEnd > winEnd {
		clampedEnd = winEnd // clamp a match wider than the window
	}
	matchStart = utf16Units(line[winStart:start])
	matchEnd = utf16Units(line[winStart:clampedEnd])
	return preview, matchStart, matchEnd, truncStart, truncEnd
}

func prevRuneBoundary(b []byte, i int) int {
	for i > 0 && !utf8.RuneStart(b[i]) {
		i--
	}
	return i
}

func nextRuneBoundary(b []byte, i int) int {
	for i < len(b) && !utf8.RuneStart(b[i]) {
		i++
	}
	return i
}
