// Package runnertest is the runner fault suite's harness: seeded link, message and filesystem
// faults, process kill helpers, a delivery ledger and leak checks. Scenarios live in this
// package's tests; later Parts add message families by extending Ledger and the daemon helpers.
package runnertest

import (
	"fmt"
	"math/rand/v2"
	"os"
	"strconv"
	"strings"
	"testing"
)

// SeedEnv names the environment variable that pins one seed.
const SeedEnv = "KIRA_CHAOS_SEED"

// fixedSeeds is the list CI runs when SeedEnv is unset.
var fixedSeeds = func() []uint64 {
	out := make([]uint64, 32)
	for i := range out {
		out[i] = uint64(i)*0x9e3779b97f4a7c15 + 1
	}
	return out
}()

// Seeds is the pinned seed, or the fixed list of 32 (the first 6 under -short).
func Seeds(t testing.TB) []uint64 {
	t.Helper()
	if v := os.Getenv(SeedEnv); v != "" {
		n, err := strconv.ParseUint(v, 10, 64)
		if err != nil {
			t.Fatalf("%s=%q: %v", SeedEnv, v, err)
		}
		return []uint64{n}
	}
	if testing.Short() {
		return fixedSeeds[:6]
	}
	return fixedSeeds
}

// NewRand is the seeded source every fault draws from.
func NewRand(seed uint64) *rand.Rand { return rand.New(rand.NewPCG(seed, seed^0xdeadbeefcafef00d)) }

// Each runs fn once per seed as the subtest seed=<n>. A failure logs the seed and the command that
// replays it.
func Each(t *testing.T, fn func(t *testing.T, r *rand.Rand)) {
	t.Helper()
	Some(t, len(fixedSeeds), fn)
}

// Some is Each limited to the first n seeds, for scenarios that start real processes. A pinned
// seed always runs.
func Some(t *testing.T, n int, fn func(t *testing.T, r *rand.Rand)) {
	t.Helper()
	seeds := Seeds(t)
	if len(seeds) > n {
		seeds = seeds[:n]
	}
	top, _, _ := strings.Cut(t.Name(), "/")
	for _, seed := range seeds {
		t.Run(fmt.Sprintf("seed=%d", seed), func(t *testing.T) {
			t.Cleanup(func() {
				if t.Failed() {
					t.Logf("seed=%d replay: %s=%d go test ./internal/runner/... -run '^%s$'", seed, SeedEnv, seed, top)
				}
			})
			fn(t, NewRand(seed))
		})
	}
}
