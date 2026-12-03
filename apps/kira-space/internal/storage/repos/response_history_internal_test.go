package repos

import "testing"

// historyByteBudget is read only by Record's sweep; this lets repos_test exercise it without 128
// MiB of rows.
func SetHistoryByteBudgetForTest(t *testing.T, n int) {
	t.Helper()
	orig := historyByteBudget
	historyByteBudget = n
	t.Cleanup(func() { historyByteBudget = orig })
}
