//go:build darwin && cgo

package metrics

import (
	"os"
	"syscall"
	"testing"
	"time"
)

// Cannot run in this sandbox (no macOS toolchain); run it on a real Mac, and record the result,
// including the machine's numer/denom, in docs/PERF.md.
func TestDefaultProbe_CPUTimeMatchesGetrusage(t *testing.T) {
	pid := int32(os.Getpid())

	var before syscall.Rusage
	if err := syscall.Getrusage(syscall.RUSAGE_SELF, &before); err != nil {
		t.Fatalf("Getrusage: %v", err)
	}
	probeBefore, ok := defaultProbe(pid)
	if !ok {
		t.Fatal("defaultProbe failed reading this test's own process")
	}

	burnCPU(300 * time.Millisecond)

	var after syscall.Rusage
	if err := syscall.Getrusage(syscall.RUSAGE_SELF, &after); err != nil {
		t.Fatalf("Getrusage: %v", err)
	}
	probeAfter, ok := defaultProbe(pid)
	if !ok {
		t.Fatal("defaultProbe failed reading this test's own process")
	}

	wantDelta := (timevalSeconds(after.Utime) + timevalSeconds(after.Stime)) -
		(timevalSeconds(before.Utime) + timevalSeconds(before.Stime))
	gotDelta := probeAfter.cpuSeconds - probeBefore.cpuSeconds

	const tolerance = 0.25 // seconds
	if diff := gotDelta - wantDelta; diff > tolerance || diff < -tolerance {
		t.Errorf("probe cpuSeconds delta = %.4fs, want ~%.4fs (getrusage, diff %.4fs > %.4fs tolerance) — "+
			"check probe_darwin.go's mach_timebase_info conversion", gotDelta, wantDelta, diff, tolerance)
	}
}

func timevalSeconds(tv syscall.Timeval) float64 {
	return float64(tv.Sec) + float64(tv.Usec)/1e6
}

// burnCPU spins (not sleeps) for at least d of wall-clock time, so RUSAGE_SELF's Utime actually
// accumulates something measurable within the test's own tolerance.
func burnCPU(d time.Duration) {
	deadline := time.Now().Add(d)
	x := 0
	for time.Now().Before(deadline) {
		x++
	}
	_ = x
}
