// Package metrics is the Go analogue of Electron's app.getAppMetrics(): it sums memory and CPU across the
// app's process set on a timer. Memory is RSS everywhere except darwin, where it is ri_phys_footprint
// (proc_pid_rusage(RUSAGE_INFO_V2)), the figure Activity Monitor shows; it excludes shared system pages
// RSS double-counts across a multi-process set. cmd/g1measure, a throwaway RSS-only tool, is unaffected.
//
// The process set is not obvious, and a wrong set invalidates any measurement. Three disjoint groups.
// App: a native webview's helpers (WebKitGTK's WebProcess/NetworkProcess on Linux, WKWebView's
// com.apple.WebKit.* on macOS) are not ppid children of this process, so the app is matched by
// executable path substring. Agents: descendant trees of the root pids in procroots.Agents (passed in),
// walked over the one process table listed per tick; an agent pid never also counts as App. Scripts:
// descendant trees of root pids in procroots.Scripts, minus agent pids.
package metrics

import (
	"log/slog"
	"runtime"
	"strings"
	"time"

	"github.com/shirou/gopsutil/v4/process"
)

// Sample mirrors packages/shared/protocol/events.ts's AppMetricsSample. CPUPercent is normalized to the
// machine's whole capacity (0-100, occasionally a hair over from jitter), not the per-core sum `top`
// reports (350% on a busy quad-core). StatusBar.vue renders a plain "N%" without clamping in 4
// characters of width, so a per-core sum would mislead and overflow. MemoryBytes: see the package doc.
// LogicalCPUs and ProcessCount let a renderer state what CPUPercent is a percentage of and how many
// processes MemoryBytes covers; ProcessCount counts the pids that answered the probe this tick, not
// those discovered.
type Sample struct {
	CPUPercent   float64 `json:"cpuPercent"`  // App + Agents + Scripts, clamped 0..100
	MemoryBytes  uint64  `json:"memoryBytes"` // App + Agents + Scripts
	LogicalCPUs  int     `json:"logicalCPUs"`
	ProcessCount int     `json:"processCount"` // App + Agents + Scripts
	App          Usage   `json:"app"`
	Agents       Usage   `json:"agents"`
	Scripts      Usage   `json:"scripts"`
}

// Usage is one process group's share of a Sample.
type Usage struct {
	CPUPercent   float64 `json:"cpuPercent"`
	MemoryBytes  uint64  `json:"memoryBytes"`
	ProcessCount int     `json:"processCount"`
}

// ProcessSet is one tick's process groups. A pid is in at most one.
type ProcessSet struct{ App, Agents, Scripts []int32 }

// cpuState is one pid's cumulative CPU time, tagged with the OS process-creation time it was read from.
// The tag tells two samples of one pid from two processes sharing a pid number: a short-lived helper can
// exit and its pid be recycled within one interval, and a delta across that boundary is meaningless
// (often negative).
type cpuState struct {
	time       float64
	createTime int64
}

// procSample is one probe's answer for a pid: the identity tag (createTime, as in cpuState) plus the two
// readings Sample needs. Sampler.probe is the seam every platform's syscalls sit behind, so Sample,
// cpuDeltaPercent and CachedPIDs never call an OS API directly.
type procSample struct {
	cpuSeconds float64
	memBytes   uint64
	createTime int64
}

// cpuSanityThresholdPercent is cpuDeltaPercent's sanity bound: a normalized reading above it before
// clamping is an accounting bug (stale-baseline spike, bad probe read), not jitter, and is logged even
// though the emitted sample is clamped.
const cpuSanityThresholdPercent = 110

// Sampler keeps the previous CPU-time sample so CPUPercent reports a live delta (as cpu.percentCPUUsage
// did), not gopsutil's cumulative-since-start figure, normalized by the logical core count into 0-100.
type Sampler struct {
	// 	// pids also returns any procSample its call already obtained for some of the returned pids:
	// 	// CachedPIDs.PIDs's rescan probes every pid for its createTime anyway, so Sample reuses that result
	// 	// instead of probing the same pid twice in a tick. nil/empty is always valid (a revalidate-only tick
	// 	// has no fresh probe data; pids-only callers return nil).
	pids        func() (ProcessSet, map[int32]procSample, error)
	probe       func(pid int32) (procSample, bool)
	prevCPU     map[int32]cpuState
	prevAt      time.Time
	logicalCPUs int
}

// NewSampler takes a pid-discovery function so the caller decides how the process set is found (see Sum
// for this app's bundle-matching one). The per-process probe is always defaultProbe (platform-selected:
// probe_darwin.go/probe_other.go); no production caller needs another.
func NewSampler(pids func() (ProcessSet, map[int32]procSample, error)) *Sampler {
	return &Sampler{pids: pids, probe: defaultProbe, prevCPU: map[int32]cpuState{}, logicalCPUs: runtime.NumCPU()}
}

func (s *Sampler) Sample() (Sample, error) {
	set, fresh, err := s.pids()
	if err != nil {
		return Sample{}, err
	}

	// 	// A failed probe drops a pid from both readings for the tick, not a zero: cpuState.time is
	// 	// cumulative, so a zero would read next tick as the pid's whole lifetime CPU in one window.
	collect := func(ids []int32) (Usage, map[int32]cpuState) {
		var u Usage
		now := make(map[int32]cpuState, len(ids))
		for _, pid := range ids {
			ps, ok := fresh[pid]
			if !ok {
				ps, ok = s.probe(pid)
			}
			if !ok {
				continue
			}
			u.MemoryBytes += ps.memBytes
			u.ProcessCount++
			now[pid] = cpuState{time: ps.cpuSeconds, createTime: ps.createTime}
		}
		return u, now
	}
	app, appNow := collect(set.App)
	agents, agentNow := collect(set.Agents)
	scripts, scriptNow := collect(set.Scripts)

	now := time.Now()
	if !s.prevAt.IsZero() {
		elapsed := now.Sub(s.prevAt).Seconds()
		app.CPUPercent = cpuDeltaPercent(s.prevCPU, appNow, elapsed, s.logicalCPUs)
		agents.CPUPercent = cpuDeltaPercent(s.prevCPU, agentNow, elapsed, s.logicalCPUs)
		scripts.CPUPercent = cpuDeltaPercent(s.prevCPU, scriptNow, elapsed, s.logicalCPUs)
	}
	cpuNow := make(map[int32]cpuState, len(appNow)+len(agentNow)+len(scriptNow))
	for _, m := range []map[int32]cpuState{appNow, agentNow, scriptNow} {
		for pid, c := range m {
			cpuNow[pid] = c
		}
	}
	s.prevCPU = cpuNow
	s.prevAt = now

	return Sample{
		CPUPercent:   min(app.CPUPercent+agents.CPUPercent+scripts.CPUPercent, 100),
		MemoryBytes:  app.MemoryBytes + agents.MemoryBytes + scripts.MemoryBytes,
		LogicalCPUs:  s.logicalCPUs,
		ProcessCount: app.ProcessCount + agents.ProcessCount + scripts.ProcessCount,
		App:          app,
		Agents:       agents,
		Scripts:      scripts,
	}, nil
}

// cpuDeltaPercent is Sample's delta math as a pure function, so the pid-reuse guard and core-count
// normalization are testable without an OS process. A pid contributes only if it named the same process
// (matching createTime) in both snapshots: one missing from prev (new, or its probe failed last tick) or
// with a changed createTime (pid reused) contributes nothing this tick, not a delta against a stranger's
// CPU time. A per-pid delta that goes backwards is clamped to 0 rather than subtracted from other pids,
// and the result is clamped to [0, 100]. A raw value above cpuSanityThresholdPercent is logged once with
// the pids that produced it.
func cpuDeltaPercent(prev, cur map[int32]cpuState, elapsedSeconds float64, logicalCPUs int) float64 {
	if elapsedSeconds <= 0 || logicalCPUs <= 0 {
		return 0
	}
	var deltaSum float64
	var contributors []int32
	for pid, c := range cur {
		p, ok := prev[pid]
		if !ok || p.createTime != c.createTime {
			continue
		}
		delta := (c.time - p.time) / elapsedSeconds
		if delta < 0 {
			delta = 0
		}
		deltaSum += delta
		if delta > 0 {
			contributors = append(contributors, pid)
		}
	}

	raw := deltaSum * 100 / float64(logicalCPUs)
	if raw > cpuSanityThresholdPercent {
		slog.Warn("cpu sample exceeded sanity threshold, clamping", "scope", "metrics", "percent", raw, "pids", contributors)
	}
	switch {
	case raw < 0:
		return 0
	case raw > 100:
		return 100
	default:
		return raw
	}
}

// procEntry is one listProcesses result: a pid with its parent pid and executable path. Platform-
// independent, so the darwin/other split concerns only how the process table is enumerated.
type procEntry struct {
	pid  int32
	ppid int32
	exe  string
}

// AppProcessSet finds this app's process set: pids matching anchorNeedles directly (this app's
// executable, under a unique bundle path), plus pids matching helperNeedles (e.g. "com.apple.WebKit" for
// WKWebView's XPC helpers) that are this app's own helpers, not every process whose executable matches.
//
// The helper/anchor split exists because a webview's helpers are not ppid children (WKWebView's are
// reparented to launchd, ppid=1), so a plain substring match over-matches. Measured against gate G1:
// "com.apple.WebKit" also matched Messages' and Notes' idle helpers, inflating 215 MB to 300 MB. On
// darwin, responsibility_get_pid_responsible_for_pid (the mechanism Activity Monitor groups XPC services
// by) keeps a helper pid only when it resolves to an anchor pid. Elsewhere responsiblePID returns -1
// (unknown) and helpers are kept unfiltered, correct there because WebKitGTK's helpers are ppid children.
//
// Scans the process table once however many needles are given: per-needle scans meant several
// system-wide scans (an Exe() syscall per process) every 5s tick. listProcesses is platform-selected
// (processlist_darwin.go's proc_listpids+proc_pidpath, or processlist_other.go's gopsutil).
func AppProcessSet(anchorNeedles, helperNeedles []string) ([]int32, error) {
	set, err := ProcessSets(anchorNeedles, helperNeedles, nil, nil)
	return set.App, err
}

// ProcessSets lists the process table once and splits it into the app group (AppProcessSet's rule), the
// agent group (every root in agentRoots still in the table plus descendants) and the script group likewise
// for scriptRoots. Precedence Agents > Scripts > App: a sandbox helper (bwrap) in an agent tree counts once,
// as an agent, and an agent pid is never also a script.
func ProcessSets(anchorNeedles, helperNeedles []string, agentRoots, scriptRoots []int32) (ProcessSet, error) {
	entries, err := listProcesses()
	if err != nil {
		return ProcessSet{}, err
	}
	return groupProcesses(entries, anchorNeedles, helperNeedles, agentRoots, scriptRoots, responsibilityTracked, responsiblePID), nil
}

// groupProcesses is ProcessSets' pure core: tree walk plus classification precedence.
func groupProcesses(entries []procEntry, anchorNeedles, helperNeedles []string, agentRoots, scriptRoots []int32, tracked bool, responsible func(int32) int32) ProcessSet {
	children := make(map[int32][]int32, len(entries))
	present := make(map[int32]bool, len(entries))
	for _, e := range entries {
		present[e.pid] = true
		children[e.ppid] = append(children[e.ppid], e.pid)
	}

	// BFS with a visited set: a ppid cycle from a pid-reuse race must terminate.
	claimed := map[int32]bool{}
	walk := func(roots []int32) []int32 {
		var out, queue []int32
		for _, r := range roots {
			if present[r] && !claimed[r] {
				claimed[r] = true
				queue = append(queue, r)
			}
		}
		for len(queue) > 0 {
			pid := queue[0]
			queue = queue[1:]
			out = append(out, pid)
			for _, c := range children[pid] {
				if !claimed[c] {
					claimed[c] = true
					queue = append(queue, c)
				}
			}
		}
		return out
	}
	agents := walk(agentRoots)
	scripts := walk(scriptRoots)

	var anchors, helpers []int32
	for _, e := range entries {
		if e.exe == "" || claimed[e.pid] {
			continue
		}
		switch {
		case containsAny(e.exe, anchorNeedles):
			anchors = append(anchors, e.pid)
		case containsAny(e.exe, helperNeedles):
			helpers = append(helpers, e.pid)
		}
	}

	anchorSet := make(map[int32]bool, len(anchors))
	for _, pid := range anchors {
		anchorSet[pid] = true
	}
	app := append([]int32{}, anchors...)
	for _, pid := range helpers {
		if includeHelper(tracked, anchorSet[responsible(pid)]) {
			app = append(app, pid)
		}
	}
	return ProcessSet{App: app, Agents: agents, Scripts: scripts}
}

// includeHelper is AppProcessSet's inclusion rule, pure and platform-independent (responsibilityTracked
// is the only variable) so both branches are testable everywhere. Untracked platforms (non-darwin) include
// a helper-needle match unfiltered: those are real ppid children with no cross-app over-match risk. Darwin
// fails closed: a -1 "no distinct responsible process" answer is the belongs-to-another-app case.
func includeHelper(tracked, isAnchor bool) bool {
	if !tracked {
		return true
	}
	return isAnchor
}

func containsAny(s string, needles []string) bool {
	for _, n := range needles {
		if strings.Contains(s, n) {
			return true
		}
	}
	return false
}

// CachedPIDs wraps a pid-resolving func (AppProcessSet in production) so a fixed-cadence sampler (main.go's
// metrics ticker) does not walk every process each tick. resolve runs once every rescanEvery calls.
// Between resolves, found pids are kept while they still name the same OS process: a fresh
// process.NewProcess(pid).CreateTime() (cheap next to resolve's Exe() per process) must match the last
// resolve. A pid whose process exited, possibly with the number reused, is dropped and picked up again on
// the next resolve.
//
// It never reuses a *process.Process handle to re-check CreateTime: gopsutil caches the answer on the
// Process value, so a long-lived handle for an exited pid keeps reporting the old one.
type CachedPIDs struct {
	resolve     func() (ProcessSet, error)
	rescanEvery int
	sinceScan   int
	createTimes map[int32]int64
	group       map[int32]procGroup
}

type procGroup uint8

const (
	groupApp procGroup = iota
	groupAgents
	groupScripts
)

// NewCachedPIDs builds a CachedPIDs. rescanEvery must be at least 1 (a full resolve every call —
// pass 1 for that, not 0).
func NewCachedPIDs(resolve func() (ProcessSet, error), rescanEvery int) *CachedPIDs {
	return &CachedPIDs{resolve: resolve, rescanEvery: rescanEvery, createTimes: map[int32]int64{}, group: map[int32]procGroup{}}
}

// PIDs is the func a Ticker/Sampler calls each tick. On a rescan tick resolve's createTime check already
// probed every pid, so this hands that result to Sample as a procSample map (see Sampler.pids). A
// revalidate-only tick (sinceScan != 0) confirms createTime only and returns nil, which Sample treats as
// "probe this pid yourself".
func (c *CachedPIDs) PIDs() (ProcessSet, map[int32]procSample, error) {
	var fresh map[int32]procSample
	if c.sinceScan == 0 {
		samples, err := c.rescan()
		if err != nil {
			return ProcessSet{}, nil, err
		}
		fresh = samples
	} else {
		c.revalidate()
	}
	c.sinceScan = (c.sinceScan + 1) % c.rescanEvery

	var out ProcessSet
	for pid := range c.createTimes {
		switch c.group[pid] {
		case groupAgents:
			out.Agents = append(out.Agents, pid)
		case groupScripts:
			out.Scripts = append(out.Scripts, pid)
		default:
			out.App = append(out.App, pid)
		}
	}
	return out, fresh, nil
}

func (c *CachedPIDs) rescan() (map[int32]procSample, error) {
	set, err := c.resolve()
	if err != nil {
		return nil, err
	}
	n := len(set.App) + len(set.Agents) + len(set.Scripts)
	createTimes := make(map[int32]int64, n)
	samples := make(map[int32]procSample, n)
	group := make(map[int32]procGroup, n)
	probe := func(pids []int32, g procGroup) {
		for _, pid := range pids {
			if ps, ok := defaultProbe(pid); ok {
				createTimes[pid] = ps.createTime
				samples[pid] = ps
				group[pid] = g
			}
		}
	}
	probe(set.App, groupApp)
	probe(set.Agents, groupAgents)
	probe(set.Scripts, groupScripts)
	c.createTimes = createTimes
	c.group = group
	return samples, nil
}

func (c *CachedPIDs) revalidate() {
	for pid, want := range c.createTimes {
		got, ok := processCreateTime(pid)
		if !ok || got != want {
			delete(c.createTimes, pid)
			delete(c.group, pid)
		}
	}
}

// processCreateTime reads createTime off the probe Sampler uses, not its own NewProcess/CreateTime, so
// CachedPIDs' and cpuState's idea of "the same process" cannot diverge. defaultProbe is platform-selected:
// probe_darwin.go (native, needs cgo) or probe_other.go (gopsutil).
func processCreateTime(pid int32) (int64, bool) {
	ps, ok := defaultProbe(pid)
	if !ok {
		return 0, false
	}
	return ps.createTime, true
}

// gopsutilProbe is the gopsutil per-process probe: NewProcess (existing-pid check), MemoryInfo (RSS) and
// Times (cumulative CPU seconds), folded into one pass/fail result. probe_other.go's defaultProbe is this on
// every platform without a native footprint syscall or without cgo; probe_darwin.go's EPERM fallback uses
// gopsutilCreateTime below for its identity tag, since struct proc_taskinfo has no start time. Consumed
// only by probe_other.go (!darwin || !cgo), invisible to a darwin+cgo lint run.
//
//nolint:unused // build-tag-only consumer, see above
func gopsutilProbe(pid int32) (procSample, bool) {
	p, err := process.NewProcess(pid)
	if err != nil {
		return procSample{}, false
	}
	mi, err := p.MemoryInfo()
	if err != nil || mi == nil {
		return procSample{}, false
	}
	times, err := p.Times()
	if err != nil {
		return procSample{}, false
	}
	createTime, err := p.CreateTime()
	if err != nil {
		return procSample{}, false
	}
	return procSample{cpuSeconds: times.User + times.System, memBytes: mi.RSS, createTime: createTime}, true
}

// gopsutilCreateTime is process-creation-time alone (a sysctl kern.proc.pid on darwin): probe_darwin.go's
// EPERM-fallback identity tag, separate from gopsutilProbe so the fallback does not depend on its
// unchecked-return MemoryInfo/Times reads. Consumed only by probe_darwin.go (darwin && cgo), invisible to a
// default-target lint run.
//
//nolint:unused // build-tag-only consumer, see above
func gopsutilCreateTime(pid int32) (int64, bool) {
	p, err := process.NewProcess(pid)
	if err != nil {
		return 0, false
	}
	ct, err := p.CreateTime()
	if err != nil {
		return 0, false
	}
	return ct, true
}
