package gitops

import (
	"regexp"
	"strconv"
	"strings"
	"sync"
	"time"
)

// Progress is one decoded progress line — @kira/git-ipc's own RemoteProgress minus repoId.
type Progress struct {
	Phase   string
	Percent *int
	Done    *int
	Total   *int
	Remote  bool
}

// percentLine matches "<phase>: NN% (n/N)"; doneLine matches "<phase>: N, done.".
var (
	percentLine = regexp.MustCompile(`^(.+?):\s+(\d+)% \((\d+)/(\d+)\)`)
	doneLine    = regexp.MustCompile(`^(.+?):\s+(\d+), done\.$`)
)

// ProgressParser is a pure incremental decoder over git's own stderr progress stream, ported from
// upstream's progress.ts.
type ProgressParser struct {
	emit func(Progress)
	buf  []byte
}

// NewProgressParser constructs a parser that calls emit for every recognised line. Nothing is
// buffered across Write calls except a genuinely incomplete trailing line.
func NewProgressParser(emit func(Progress)) *ProgressParser {
	return &ProgressParser{emit: emit}
}

// maxBufferedLine bounds an incomplete line Write holds: a malicious or broken remote's side-band channel
// could otherwise grow p.buf for the whole fetch. At the cap the bytes are dropped and scanning restarts,
// so a well-formed line after an oversized one still decodes.
const maxBufferedLine = 64 << 10

// Write feeds chunk into the decoder.
func (p *ProgressParser) Write(chunk []byte) {
	p.buf = append(p.buf, chunk...)
	for {
		idx := -1
		for i, b := range p.buf {
			if b == '\r' || b == '\n' {
				idx = i
				break
			}
		}
		if idx < 0 {
			if len(p.buf) > maxBufferedLine {
				p.buf = nil
			}
			return
		}
		line := string(p.buf[:idx])
		p.buf = p.buf[idx+1:]
		p.processLine(line)
	}
}

func (p *ProgressParser) processLine(line string) {
	remote := false
	if rest, ok := strings.CutPrefix(line, "remote: "); ok {
		remote = true
		line = rest
	}
	// git pads "remote: " lines out to a fixed column (probe P7/P9) — trimmed unconditionally,
	// harmless for a line that was never padded.
	line = strings.TrimRight(line, " ")
	if line == "" {
		return
	}

	if m := percentLine.FindStringSubmatch(line); m != nil {
		percent := atoiPtr(m[2])
		done := atoiPtr(m[3])
		total := atoiPtr(m[4])
		p.emit(Progress{Phase: m[1], Percent: percent, Done: done, Total: total, Remote: remote})
		return
	}
	if m := doneLine.FindStringSubmatch(line); m != nil {
		done := atoiPtr(m[2])
		p.emit(Progress{Phase: m[1], Done: done, Remote: remote})
		return
	}
	// Unrecognised — dropped from progress, deliberately.
}

func atoiPtr(s string) *int {
	n, err := strconv.Atoi(s)
	if err != nil {
		return nil
	}
	return &n
}

// Throttle wraps emit to fire a percentage update at most once per every, per call site. A percentage-less
// update (Percent == nil) and a 100% update (a phase's last) always pass, so a phase's final state is
// emitted without a trailing timer. now is injected for tests.
func Throttle(emit func(Progress), every time.Duration, now func() time.Time) func(Progress) {
	var mu sync.Mutex
	var last time.Time
	return func(p Progress) {
		if p.Percent == nil || *p.Percent >= 100 {
			emit(p)
			return
		}
		mu.Lock()
		defer mu.Unlock()
		n := now()
		if last.IsZero() || n.Sub(last) >= every {
			last = n
			emit(p)
		}
	}
}
