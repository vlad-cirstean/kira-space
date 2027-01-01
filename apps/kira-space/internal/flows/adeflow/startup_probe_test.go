package adeflow_test

import (
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Startup probe, Go side; opt-in via KIRA_STARTUP_PROBE=1, report-only. Boots the app on a home
// with idle repos and a 200-task board, then times Restart (Quit plus appwire.Build plus
// services) and the first Board() after it. Run with -cpuprofile and read `appwire.Build`
// children in pprof.
func TestStartupProbe(t *testing.T) {
	if os.Getenv("KIRA_STARTUP_PROBE") != "1" {
		return
	}
	testx.SkipWithoutGit(t)
	app := wireapp.New(t)
	var ids []string
	for i := range 5 {
		repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"+strconv.Itoa(i)))
		ids = append(ids, app.ImportRepo(t, repo.Dir).ID)
	}
	for i := range 200 {
		createTask(t, app, "Task "+strconv.Itoa(i), ids[i%len(ids)])
	}
	board(t, app)
	n := 15
	var restart, first []time.Duration
	for range n {
		start := time.Now()
		app.Restart()
		restart = append(restart, time.Since(start))
		start = time.Now()
		b := board(t, app)
		first = append(first, time.Since(start))
		if len(b.Tasks) != 200 {
			t.Fatalf("tasks after restart: %d", len(b.Tasks))
		}
	}
	med := func(d []time.Duration) string {
		s := append([]time.Duration(nil), d...)
		sort.Slice(s, func(i, j int) bool { return s[i] < s[j] })
		return fmt.Sprintf("median=%s min=%s max=%s", s[len(s)/2], s[0], s[len(s)-1])
	}
	fmt.Printf("STARTUP restart n=%d %s\n", n, med(restart))
	fmt.Printf("STARTUP firstBoard n=%d %s\n", n, med(first))
}
