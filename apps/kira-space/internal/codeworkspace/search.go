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

// Worktree-wide search: RE2 matching, a disk walk (walkTree), a bounded worker pool. No search
// library.

// SearchRequest is the search wire shape, with Monaco find-widget options.
type SearchRequest struct {
	Query         string `json:"query"`
	Regex         bool   `json:"regex"`
	CaseSensitive bool   `json:"caseSensitive"`
	WholeWord     bool   `json:"wholeWord"`
}

// SearchMatch is one match; Line and columns are Monaco's 1-based UTF-16 positions, Preview offsets
// are UTF-16.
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

type FileMatches struct {
	Path      string        `json:"path"`
	Matches   []SearchMatch `json:"matches"`
	Truncated bool          `json:"truncated"` // this file hit MaxMatchesPerFile
}

type SearchStats struct {
	FilesScanned int  `json:"filesScanned"`
	FilesMatched int  `json:"filesMatched"`
	FilesSkipped int  `json:"filesSkipped"` // binary, tooLarge, longLine, unreadable, unsafe path
	Matches      int  `json:"matches"`
	Truncated    bool `json:"truncated"` // the run hit MaxSearchMatches and stopped early
}

const (
	// MaxSearchFileBytes reuses the viewer cap: a match the viewer cannot open is not clickable.
	MaxSearchFileBytes = MaxReadBytes
	// maxSearchLineBytes: a longer line means minified content, so the file is skipped.
	maxSearchLineBytes = 1 * 1024 * 1024
	// MaxSearchMatches is the whole-run cap.
	MaxSearchMatches  = 10_000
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

// matchesOnLine returns up to max non-overlapping matches in order.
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

// newMatcher picks bytes.Index for a plain literal, else RE2.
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

// ValidatePattern compiles the pattern without searching, so a bad regex is E_BAD_REQUEST.
func ValidatePattern(req SearchRequest) error {
	_, err := newMatcher(req)
	return err
}

// searchWorkers is min(NumCPU, 8): a scan must not starve the UI thread's IPC.
func searchWorkers() int {
	if n := runtime.NumCPU(); n < 8 {
		if n < 1 {
			return 1
		}
		return n
	}
	return 8
}

// Search streams each file's matches to onFile, called concurrently by workers; the whole-run cap
// cancels its own derived ctx.
func Search(ctx context.Context, s *Session, req SearchRequest, onFile func(FileMatches)) (SearchStats, error) {
	stats := SearchStats{}

	m, err := newMatcher(req)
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
	// Read after outcomes closes: that close follows jobs closing, which follows this write.
	var walkErr error
	go func() {
		defer close(jobs)
		walkErr = walkTree(runCtx, files, func(rel string, dir bool) error {
			if dir {
				return nil
			}
			select {
			case jobs <- rel:
				return nil
			case <-runCtx.Done():
				return runCtx.Err()
			}
		})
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
		return stats, fmt.Errorf("codeworkspace: search: %w", walkErr)
	}
	return stats, nil
}

// scanFile applies the five skip gates cheapest first; a mid-scan NUL discards collected matches.
func scanFile(files *fileservice.Service, relPath string, m matcher, buf []byte) (matches []SearchMatch, truncated bool, skipped bool) {
	// Skipped: paths outside root, directories, vanished or non-regular files, files over
	// MaxSearchFileBytes. The regular-file check precedes open: a FIFO blocks.
	info, err := files.Stat(relPath)
	if err != nil || info.Dir || !info.Mode.IsRegular() || info.Size > MaxSearchFileBytes {
		return nil, false, true
	}

	f, _, err := files.Open(relPath)
	if err != nil {
		return nil, false, true
	}
	defer f.Close()

	// Gate 3: a NUL in the first 8 KiB marks the file binary, as ReadFile does.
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
