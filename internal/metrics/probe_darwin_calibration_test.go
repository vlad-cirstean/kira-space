//go:build darwin && cgo

package metrics

import (
	"os"
	"syscall"
	"testing"
	"time"
)

// Calibrates probe_darwin.go's mach-timebase conversion (ri_user_time+ri_system_time to seconds) against
// syscall.Getrusage(RUSAGE_SELF)'s Utime+Stime, a Timeval in seconds and microseconds, POSIX, no cgo. Apple's proc_info.h
// documents no unit for the pti_total_user/_system fields rusage_info_v2's equivalents share. Applying mach_timebase_info's
// numer/denom to fields already in nanoseconds (or vice versa) gives a ~41.7x error on Apple silicon that still looks like a
// plausible CPU reading, and nothing else in this package catches it. Cannot run in this sandbox (no macOS toolchain); run it on a
// real Mac, and record the result, including the machine's numer/denom, in docs/PERF.md.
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

	// Loose tolerance: two different syscalls, two different sampling instants either side of the
	// CPU burn, not lockstep reads of the same clock. This test exists to catch a ~41.7x unit
	// error, not to assert tight agreement between two independent accounting paths.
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
