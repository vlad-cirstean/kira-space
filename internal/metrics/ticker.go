package metrics

import (
	"log/slog"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/notify"
)

// HelperNeedles is AppProcessSet's second needle set: the native-webview helper processes macOS attributes to the app's executables.
var HelperNeedles = []string{"com.apple.WebKit", "webkitgtk", "bwrap"}

const Interval = 5 * time.Second

// RescanEvery is how many Interval ticks pass between CachedPIDs' full process-table resolves. One, every tick: a larger value (12, 60s) saved rescans but cost correctness.
//
//   - CachedPIDs.revalidate only drops pids, so a process that appears after a resolve is invisible until the next one.
//   - The priming sample forces the first resolve at startup, on macOS before WKWebView spawns com.apple.WebKit.{WebContent,Networking,GPU}: the status bar showed the Go process alone for the first minute. The hole reopens whenever a WebContent process is replaced.
//
// The saved cost is not real: a full AppProcessSet resolve over 472 processes measures 1.9 ms against a 5 s Interval, a 0.04% duty cycle.
const RescanEvery = 1

// The measurement (Sampler, AppProcessSet) is done; this is only the cadence — main.go starts it
// with no subscriber yet, which is a complete behaviour, not a stub.
type Ticker struct {
	sampler  *Sampler
	interval time.Duration

	samples notify.Emitter[Sample]

	stopOnce sync.Once
	stop     chan struct{}
	done     chan struct{}
}

// NewTicker takes a pid-discovery function, exactly as NewSampler does — the caller decides how
// the process set is found (ProcessSets, in production — NewAppTicker below wires it).
func NewTicker(pids func() (ProcessSet, map[int32]procSample, error), interval time.Duration) *Ticker {
	return &Ticker{
		sampler:  NewSampler(pids),
		interval: interval,
		stop:     make(chan struct{}),
		done:     make(chan struct{}),
	}
}

// Call Start() on the result.
func NewAppTicker(appName string, agentRoots, scriptRoots func() []int32) *Ticker {
	processSet := NewCachedPIDs(
		func() (ProcessSet, error) {
			return ProcessSets([]string{appName}, HelperNeedles, agentRoots(), scriptRoots())
		},
		RescanEvery,
	)
	return NewTicker(processSet.PIDs, Interval)
}

// OnSample registers fn for every sample. It returns an unsubscribe func.
func (t *Ticker) OnSample(fn func(Sample)) (unsubscribe func()) {
	return t.samples.Subscribe(fn)
}

// Start begins sampling on its own goroutine. Call it at most once.
func (t *Ticker) Start() {
	go t.run()
}

func (t *Ticker) run() {
	defer close(t.done)

	// A priming sample sets Sampler.prevAt/prevCPU before the first tick, so the first emitted sample differences against an Interval-old baseline instead of reporting a placeholder 0% CPU.
	if _, err := t.sampler.Sample(); err != nil {
		slog.Warn("priming sample failed", "scope", "metrics", "err", err)
	}

	ticker := time.NewTicker(t.interval)
	defer ticker.Stop()
	for {
		select {
		case <-t.stop:
			return
		case <-ticker.C:
			sample, err := t.sampler.Sample()
			if err != nil {
				slog.Warn("sample failed", "scope", "metrics", "err", err)
				continue
			}
			t.samples.Emit(sample)
		}
	}
}

// Stop ends the sampling goroutine and waits for it to exit. Idempotent. Must only be called
// after Start.
func (t *Ticker) Stop() {
	t.stopOnce.Do(func() { close(t.stop) })
	<-t.done
}
