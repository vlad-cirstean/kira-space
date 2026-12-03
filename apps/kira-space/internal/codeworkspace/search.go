package codeworkspace

import (
	"bufio"
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"regexp"
	"runtime"
	"sync"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Repository-wide search: stdlib regexp (RE2) matches, EnumerateAll (git ls-files) enumerates, a bounded worker pool runs it.
// No search library: only the scanner is hand-rolled.

// SearchRequest is the search wire shape; its options follow Monaco's find widget (case, whole-word, regex).
type SearchRequest struct {
	Query         string `json:"query"`
	Regex         bool   `json:"regex"`
	CaseSensitive bool   `json:"caseSensitive"`
	WholeWord     bool   `json:"wholeWord"`
}

// SearchMatch is one match; Line, Column and EndColumn are Monaco's 1-based line and UTF-16 column, and
// PreviewMatchStart/End are UTF-16 offsets into Preview (the line text, EOL stripped, possibly windowed).
type SearchMatch struct {
	Line              int    `json:"line"`
	Column            int    `json:"column"`
	EndColumn         int    `json:"endColumn"`
	Preview           string `json:"preview"`
	PreviewMatchStart int    `json:"previewMatchStart"`
	PreviewMatchEnd   int    `json:"previewMatchEnd"`
	TruncatedStart    bool   `json:"truncatedStart"`
	TruncatedEnd      bool   `json:"truncatedEnd"`
}

// FileMatches is one file's matches, streamed to onFile.
type FileMatches struct {
	Path      string        `json:"path"`
	Matches   []SearchMatch `json:"matches"`
	Truncated bool          `json:"truncated"` // this file hit MaxMatchesPerFile
}

// SearchStats reports one run's work for the status line.
type SearchStats struct {
	FilesScanned int  `json:"filesScanned"`
	FilesMatched int  `json:"filesMatched"`
	FilesSkipped int  `json:"filesSkipped"` // binary, tooLarge, longLine, unreadable, unsafe path
	Matches      int  `json:"matches"`
	Truncated    bool `json:"truncated"` // the run hit MaxSearchMatches and stopped early
}

const (
	// MaxSearchFileBytes reuses the viewer cap: a match in a file the viewer cannot open is not clickable.
	MaxSearchFileBytes = MaxReadBytes
	// maxSearchLineBytes: a longer line means generated or minified content, so the whole file is skipped.
	maxSearchLineBytes = 1 * 1024 * 1024
	// MaxSearchMatches is the whole-run cap (coalescer flush count is unrelated and smaller).
	MaxSearchMatches = 10_000
	// MaxMatchesPerFile bounds one file's contribution, independent of the run cap.
	MaxMatchesPerFile = 500
	// previewMaxBytes and previewLeadBytes size the preview window; the lead is kept before a windowed match.
	previewMaxBytes  = 512
	previewLeadBytes = 64
)

// matcher is the seam between finding a match on a line and the rest of the scan: bytes.Index fast path, RE2 otherwise.
type matcher interface {
	// find returns the next match in line at or after byte offset from; ok is false when none.
	find(line []byte, from int) (start, end int, ok bool)
}

// literalMatcher is the case-sensitive, non-regex, non-whole-word fast path: bytes.Index, no allocation.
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

// regexMatcher covers every other combination with RE2, so a user pattern cannot backtrack exponentially.
type regexMatcher struct{ re *regexp.Regexp }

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

// matchesOnLine returns up to max non-overlapping matches in line, in order. FindAllIndex evaluates
// every match against the real, whole-line context.
func matchesOnLine(m matcher, line []byte, max int) [][]int {
	if max <= 0 {
		return nil
	}
	if rm, ok := m.(regexMatcher); ok {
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

// newMatcher picks bytes.Index for a plain literal, else RE2: whole-word wraps the pattern in \b(?:…)\b, case-insensitive prefixes (?i).
func newMatcher(req SearchRequest) (matcher, error) {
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
	return regexMatcher{re: re}, nil
}

// ValidatePattern compiles req's pattern without searching, so a bad regex is E_BAD_REQUEST on the bound call, not a stream error.
func ValidatePattern(req SearchRequest) error {
	_, err := newMatcher(req)
	return err
}

// searchWorkers is min(NumCPU, 8): a foreground scan must not starve the UI thread's IPC.
func searchWorkers() int {
	if n := runtime.NumCPU(); n < 8 {
		if n < 1 {
			return 1
		}
		return n
	}
	return 8
}

// Search streams each file's matches from EnumerateAll(s.Root) to onFile, which worker goroutines call concurrently (the bridge's
// searchCoalescer locks). It derives its own cancel so the whole-run cap stops work without cancelling the caller's ctx.
func Search(ctx context.Context, s *Session, req SearchRequest, onFile func(FileMatches)) (SearchStats, error) {
	stats := SearchStats{}

	m, err := newMatcher(req)
	if err != nil {
		return stats, fmt.Errorf("codeworkspace: search: %w", err)
	}

	// One ls-files spawn per run: a cached ListFiles tree may be minutes stale.
	paths, err := EnumerateAll(ctx, s.Runner, s.GitPath, s.Root)
	if err != nil {
		return stats, fmt.Errorf("codeworkspace: search: %w", err)
	}
	files, err := s.Files()
	if err != nil {
		return stats, fmt.Errorf("codeworkspace: search: %w", err)
	}

	runCtx, cancel := context.WithCancel(ctx)
	defer cancel()

	type outcome struct {
		path      string
		matches   []SearchMatch
		truncated bool
		skipped   bool
	}

	jobs := make(chan string)
	outcomes := make(chan outcome)

	var wg sync.WaitGroup
	workers := searchWorkers()
	for range workers {
		wg.Add(1)
		go func() {
			defer wg.Done()
			// One reusable read buffer per worker bounds memory.
			buf := make([]byte, 0, 64*1024)
			for path := range jobs {
				matches, truncated, skipped := scanFile(files, path, m, buf)
				select {
				case outcomes <- outcome{path: path, matches: matches, truncated: truncated, skipped: skipped}:
				case <-runCtx.Done():
					return
				}
			}
		}()
	}
	go func() {
		wg.Wait()
		close(outcomes)
	}()
	go func() {
		defer close(jobs)
		for _, p := range paths {
			select {
			case jobs <- p:
			case <-runCtx.Done():
				return
			}
		}
	}()

	for o := range outcomes {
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

		if stats.Matches >= MaxSearchMatches && !stats.Truncated {
			// Whole-run cap: cancel so workers stop starting files, then drain in-flight outcomes
			// so no worker goroutine leaks or blocks on send.
			stats.Truncated = true
			cancel()
		}
	}

	if stats.Truncated {
		return stats, nil
	}
	return stats, ctx.Err()
}

// scanFile applies the five skip gates in order, cheapest first, then the column and preview rules. skipped is true when any
// gate tripped, including gate 4's mid-scan NUL, which discards matches already collected.
func scanFile(files *fileservice.Service, relPath string, m matcher, buf []byte) (matches []SearchMatch, truncated bool, skipped bool) {
	// Paths outside root (including via a committed symlink), directories, vanished or non-regular files and files over MaxSearchFileBytes are skipped.
	// The regular-file check precedes open: opening a FIFO blocks and would pin a worker forever.
	info, err := files.Stat(relPath)
	if err != nil || info.Dir || !info.Mode.IsRegular() || info.Size > MaxSearchFileBytes {
		return nil, false, true
	}

	f, _, err := files.Open(relPath)
	if err != nil {
		return nil, false, true
	}
	defer f.Close()

	// Gate 3: a NUL in the first 8 KiB marks the file binary, as ReadFile does (Peek does not advance, so the scanner sees byte 0).
	br := bufio.NewReaderSize(io.LimitReader(f, MaxSearchFileBytes+1), binarySniffBytes)
	peek, _ := br.Peek(binarySniffBytes)
	if bytes.IndexByte(peek, 0) >= 0 {
		return nil, false, true
	}

	scanner := bufio.NewScanner(br)
	scanner.Buffer(buf[:0], maxSearchLineBytes)

	line := 0
	for scanner.Scan() {
		line++
		// Rule 1 (textpos.go): a CRLF line's '\r' is not Monaco line content; strip it before matching and preview.
		raw := bytes.TrimSuffix(scanner.Bytes(), []byte("\r"))

		lineChecked := false
		for _, loc := range matchesOnLine(m, raw, MaxMatchesPerFile-len(matches)) {
			start, end := loc[0], loc[1]
			if !lineChecked {
				// Gate 4: once per matching line. A NUL here means the body is not the ASCII gate 3's peek suggested, so the whole file
				// (earlier collected matches included) is dropped.
				if bytes.IndexByte(raw, 0) >= 0 {
					return nil, false, true
				}
				lineChecked = true
			}

			preview, pmStart, pmEnd, truncStart, truncEnd := buildPreview(raw, start, end)
			matches = append(matches, SearchMatch{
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
		// Gate 5 (bufio.ErrTooLong) and any mid-read failure skip the file whole: a partial result would mislead.
		return nil, false, true
	}
	return matches, truncated, false
}

// buildPreview returns the preview for a line with a match at byte span start..end, plus the match's UTF-16 offsets into it.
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
		clampedEnd = winEnd // clamp a match wider than the window to its end.
	}
	matchStart = utf16Units(line[winStart:start])
	matchEnd = utf16Units(line[winStart:clampedEnd])
	return preview, matchStart, matchEnd, truncStart, truncEnd
}

// prevRuneBoundary returns the largest index <= i that starts a UTF-8 rune (an invalid byte counts as one).
func prevRuneBoundary(b []byte, i int) int {
	for i > 0 && !utf8.RuneStart(b[i]) {
		i--
	}
	return i
}

// nextRuneBoundary returns the smallest index >= i that starts a UTF-8 rune, or len(b).
func nextRuneBoundary(b []byte, i int) int {
	for i < len(b) && !utf8.RuneStart(b[i]) {
		i++
	}
	return i
}
