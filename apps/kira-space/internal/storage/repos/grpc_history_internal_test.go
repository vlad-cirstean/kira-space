package repos

import "testing"

// SetGrpcHistoryByteBudgetForTest overrides the global byte budget for one test, so an external repos_test test can exercise Record's real sweep without 32 MiB of rows.
func SetGrpcHistoryByteBudgetForTest(t *testing.T, n int) {
	t.Helper()
	orig := grpcHistoryByteBudget
	grpcHistoryByteBudget = n
	t.Cleanup(func() { grpcHistoryByteBudget = orig })
}
