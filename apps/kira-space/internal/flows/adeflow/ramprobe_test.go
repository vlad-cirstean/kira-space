package adeflow_test

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// RAM probe, Go side of the `ade-agents` world; opt-in via KIRA_RAM_PROBE=1.

const (
	ramLive     = 10
	ramArchived = 200
	ramRunning  = 4
	ramFrameMB  = 2
)

// ramClass: PSS splits shared pages between the processes that map them, so AnonMb is the stable
// figure; the app class's AnonMb is the backend's own memory.
type ramClass struct {
	Count  int     `json:"count"`
	PssMb  float64 `json:"pssMb"`
	AnonMb float64 `json:"anonMb"`
}

type ramRecord struct {
	Checkpoint string              `json:"checkpoint"`
	Classes    map[string]ramClass `json:"classes"`
	Peak       map[string]ramClass `json:"peak,omitempty"`
}

func round2(f float64) float64 { return float64(int(f*100+0.5)) / 100 }

func procPPID(pid int) (int, bool) {
	raw, err := os.ReadFile("/proc/" + strconv.Itoa(pid) + "/stat")
	if err != nil {
		return 0, false
	}
	s := string(raw)
	i := strings.LastIndexByte(s, ')')
	if i < 0 {
		return 0, false
	}
	f := strings.Fields(s[i+1:])
	if len(f) < 2 {
		return 0, false
	}
	ppid, err := strconv.Atoi(f[1])
	return ppid, err == nil
}

func procPss(pid int) (pss, anon float64) {
	raw, err := os.ReadFile("/proc/" + strconv.Itoa(pid) + "/smaps_rollup")
	if err != nil {
		return 0, 0
	}
	for _, l := range strings.Split(string(raw), "\n") {
		f := strings.Fields(l)
		if len(f) < 2 {
			continue
		}
		kb, _ := strconv.ParseUint(f[1], 10, 64)
		switch f[0] {
		case "Pss:":
			pss = mb(kb << 10)
		case "Anonymous:":
			anon = mb(kb << 10)
		}
	}
	return pss, anon
}

// classify names one descendant: app (the backend, by program name), shell, claude-fake (the
// re-executed test binary standing in for claude), git or other.
func classify(pid int, selfExe string) string {
	comm, _ := os.ReadFile("/proc/" + strconv.Itoa(pid) + "/comm")
	cmdRaw, _ := os.ReadFile("/proc/" + strconv.Itoa(pid) + "/cmdline")
	name := strings.TrimSpace(string(comm))
	cmd := strings.ReplaceAll(string(cmdRaw), "\x00", " ")
	exe, _ := os.Readlink("/proc/" + strconv.Itoa(pid) + "/exe")
	switch {
	case strings.HasPrefix(filepath.Base(exe), "kira-"):
		return "app"
	case name == "git" && strings.Contains(cmd, "cat-file"):
		return "git-cat-file"
	case name == "git":
		return "git-other"
	case exe == selfExe || strings.HasPrefix(cmd, "claude"):
		return "claude-fake"
	case name == "zsh" || name == "bash" || name == "sh" || name == "fish":
		return "shell"
	}
	return "other"
}

// processTable sums PSS per class over every descendant of the test process.
func processTable() map[string]ramClass {
	self := os.Getpid()
	selfExe, _ := os.Readlink("/proc/self/exe")
	ents, _ := os.ReadDir("/proc")
	parent := map[int]int{}
	for _, e := range ents {
		pid, err := strconv.Atoi(e.Name())
		if err != nil {
			continue
		}
		if ppid, ok := procPPID(pid); ok {
			parent[pid] = ppid
		}
	}
	out := map[string]ramClass{}
	for pid := range parent {
		mine := false
		for p := pid; !mine && p > 1; p = parent[p] {
			mine = parent[p] == self
		}
		if !mine {
			continue
		}
		c := classify(pid, selfExe)
		cur := out[c]
		cur.Count++
		pss, anon := procPss(pid)
		cur.PssMb += pss
		cur.AnonMb += anon
		out[c] = cur
	}
	for k, v := range out {
		v.PssMb, v.AnonMb = round2(v.PssMb), round2(v.AnonMb)
		out[k] = v
	}
	return out
}

type ramProbe struct {
	t   *testing.T
	out string
}

func (p *ramProbe) checkpoint(cp string, peak map[string]ramClass) {
	p.t.Helper()
	rec := ramRecord{Checkpoint: cp, Classes: processTable(), Peak: peak}
	if rec.Classes["app"].Count != 1 {
		p.t.Fatalf("app processes at %s = %d, want the one backend", cp, rec.Classes["app"].Count)
	}
	line, _ := json.Marshal(rec)
	fmt.Printf("GORAM %s %s\n", cp, line)
	f, err := os.OpenFile(filepath.Join(p.out, "space-go.jsonl"), os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0o644)
	if err != nil {
		p.t.Fatal(err)
	}
	_, _ = f.Write(append(line, '\n'))
	_ = f.Close()
}

// samplePeaks polls the process table every 500 ms until stop, which returns per-class peak count
// and PSS.
func samplePeaks() (stop func() map[string]ramClass) {
	var mu sync.Mutex
	peak := map[string]ramClass{}
	done := make(chan struct{})
	var wg sync.WaitGroup
	wg.Add(1)
	go func() {
		defer wg.Done()
		tick := time.NewTicker(500 * time.Millisecond)
		defer tick.Stop()
		for {
			select {
			case <-done:
				return
			case <-tick.C:
				tbl := processTable()
				mu.Lock()
				for k, v := range tbl {
					cur := peak[k]
					cur.Count = max(cur.Count, v.Count)
					cur.PssMb = max(cur.PssMb, v.PssMb)
					cur.AnonMb = max(cur.AnonMb, v.AnonMb)
					peak[k] = cur
				}
				mu.Unlock()
			}
		}
	}()
	return func() map[string]ramClass {
		close(done)
		wg.Wait()
		return peak
	}
}

// ramFrames writes about mb MB of Claude-like full-screen redraws (40 colored 190-column lines) and
// returns the path.
func ramFrames(t *testing.T, dir string, megabytes int) string {
	t.Helper()
	var b strings.Builder
	for f := 0; b.Len() < megabytes<<20; f++ {
		b.WriteString("\x1b[2J\x1b[H")
		for l := 0; l < 40; l++ {
			text := fmt.Sprintf("agent frame %d line %d ", f, l)
			text += strings.Repeat(strconv.Itoa(l%10), max(0, 190-len(text)))
			fmt.Fprintf(&b, "\x1b[3%dm%s\x1b[0m\r\n", l%6+1, text)
		}
	}
	path := filepath.Join(dir, "frames.bin")
	if err := os.WriteFile(path, []byte(b.String()), 0o644); err != nil {
		t.Fatal(err)
	}
	return path
}

func ramOutDir(t *testing.T) string {
	t.Helper()
	out := os.Getenv("KIRA_RAM_OUT")
	root, err := filepath.Abs("../../../../..")
	if err != nil {
		t.Fatal(err)
	}
	switch {
	case out == "":
		out = filepath.Join(root, "apps/kira-space/perf-ram/go", strconv.FormatInt(time.Now().Unix(), 10))
	case !filepath.IsAbs(out):
		out = filepath.Join(root, out)
	}
	if err := os.MkdirAll(out, 0o755); err != nil {
		t.Fatal(err)
	}
	return out
}

func TestRAMProbeAgents(t *testing.T) {
	if os.Getenv("KIRA_RAM_PROBE") != "1" {
		t.Skip("set KIRA_RAM_PROBE=1 to run the P693 Go RAM probe")
	}
	probe := &ramProbe{t: t, out: ramOutDir(t)}
	dir := t.TempDir()
	never := filepath.Join(dir, "never")
	t.Cleanup(func() { _ = os.WriteFile(never, nil, 0o644) })
	app := wireapp.New(t, wireapp.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{Emit: ramFrames(t, dir, ramFrameMB), WaitFile: never}}})
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	rec := app.ImportRepo(t, repo.Dir)

	board(t, app)
	probe.checkpoint("boot", nil)

	live := make([]adewire.Task, ramLive)
	for i := range live {
		live[i] = createTask(t, app, "Live task "+strconv.Itoa(i), rec.ID)
	}
	for i := 0; i < ramArchived; i++ {
		tk := createTask(t, app, "Archived task "+strconv.Itoa(i)+": ship the billing export", rec.ID)
		if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: tk.ID}); err != nil {
			t.Fatalf("ArchiveTask %d: %v", i, err)
		}
	}
	b := board(t, app)
	t.Logf("board: %d tasks, %d history", len(b.Tasks), len(history(t, app)))
	probe.checkpoint("board200", nil)

	sessions := make([]adewire.Launch, ramRunning)
	for i := range sessions {
		br := branchOf(t, b, live[i].ID, rec.ID)
		named, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: br.ID, Name: "feat/ram-" + strconv.Itoa(i)})
		if err != nil {
			t.Fatal(err)
		}
		l, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: named.ID})
		if err != nil {
			t.Fatal(err)
		}
		openLaunch(t, app, l)
		sessions[i] = l
	}
	for _, l := range sessions {
		waitSession(t, app, l.SessionID, "running")
	}
	probe.checkpoint("sessions4", nil)

	time.Sleep(60 * time.Second)
	probe.checkpoint("idle60", nil)

	stop := samplePeaks()
	for i := 0; i < 50; i++ {
		est := strconv.Itoa(i%7+1) + "h"
		if _, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: live[4].ID, Patch: adewire.TaskPatch{Est: &est}}); err != nil {
			t.Fatal(err)
		}
		board(t, app)
		if _, err := app.W.AdeTask.Sessions(ctx); err != nil {
			t.Fatal(err)
		}
		time.Sleep(150 * time.Millisecond)
	}
	probe.checkpoint("pushes50", stop())

	for _, l := range sessions {
		if err := app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: l.SessionID}); err != nil {
			t.Fatal(err)
		}
	}
	for _, l := range sessions {
		waitSession(t, app, l.SessionID, "stopped")
	}
	testx.WaitUntil(t, 10*time.Second, func() bool { return processTable()["claude-fake"].Count == 0 })
	probe.checkpoint("stopped4", nil)

	time.Sleep(10 * time.Second)
	probe.checkpoint("final", nil)
	keys := make([]string, 0)
	for k := range processTable() {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	t.Logf("process classes at end: %v", keys)
}
