package repos

import "testing"

// SetGrpcHistoryByteBudgetForTest overrides the global byte budget for one test, so repos_test
// exercises Record's sweep without 32 MiB of rows.
func SetGrpcHistoryByteBudgetForTest(t *testing.T, n int) {
	t.Helper()
	orig := grpcHistoryByteBudget
	grpcHistoryByteBudget = n
	t.Cleanup(func() { grpcHistoryByteBudget = orig })
}
