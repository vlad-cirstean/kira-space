package metrics

import (
	"log/slog"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/notify"
)

// HelperNeedles is AppProcessSet's second needle set: the native-webview helper processes macOS
// attributes to the app's executables.
var HelperNeedles = []string{"com.apple.WebKit", "webkitgtk", "bwrap"}

const Interval = 5 * time.Second

// RescanEvery is the ticks between CachedPIDs' full resolves, one: revalidate only drops pids, so a
// process spawned after a resolve (macOS WebKit helpers) stays invisible until the next. A full
// resolve costs 1.9 ms against a 5 s Interval.
const RescanEvery = 1

// This is only the cadence: main.go starts it with no subscriber yet, a complete behaviour.
type Ticker struct {
	sampler  *Sampler
	interval time.Duration

	samples notify.Emitter[Sample]

	stopOnce sync.Once
	stop     chan struct{}
	done     chan struct{}
}

// NewTicker takes a pid-discovery function, as NewSampler does; production passes ProcessSets via
// NewAppTicker.
func NewTicker(pids func() (ProcessSet, map[int32]procSample, error), interval time.Duration) *Ticker {
	return &Ticker{
		sampler:  NewSampler(pids),
		interval: interval,
		stop:     make(chan struct{}),
		done:     make(chan struct{}),
	}
}

func NewAppTicker(appName string, agentRoots, scriptRoots func() []int32) *Ticker {
	processSet := NewCachedPIDs(
		func() (ProcessSet, error) {
			return ProcessSets([]string{appName}, HelperNeedles, agentRoots(), scriptRoots())
		},
		RescanEvery,
	)
	return NewTicker(processSet.PIDs, Interval)
}

func (t *Ticker) OnSample(fn func(Sample)) (unsubscribe func()) {
	return t.samples.Subscribe(fn)
}

// Start begins sampling on its own goroutine; call it at most once.
func (t *Ticker) Start() {
	go t.run()
}

func (t *Ticker) run() {
	defer close(t.done)

	// A priming sample sets Sampler.prevAt/prevCPU so the first emitted sample differences against
	// an Interval-old baseline, not a placeholder 0%.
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
