package repos_test

import (
	"database/sql"
	"strings"
	"testing"
)

// Migration 0013_p21r3_history_bytes_index.sql adds a covering index on exactly that column to each
// table; this pins that SQLite's query planner uses it (an index-only scan), not just that the
// index exists.

func explainPlanDetail(t *testing.T, db *sql.DB, query string) string {
	t.Helper()
	rows, err := db.Query(query)
	if err != nil {
		t.Fatalf("EXPLAIN QUERY PLAN: %v", err)
	}
	defer rows.Close()
	var details []string
	for rows.Next() {
		var id, parent, notused int
		var detail string
		if err := rows.Scan(&id, &parent, &notused, &detail); err != nil {
			t.Fatalf("scan plan row: %v", err)
		}
		details = append(details, detail)
	}
	if err := rows.Err(); err != nil {
		t.Fatalf("plan rows: %v", err)
	}
	return strings.Join(details, " | ")
}

func TestResponseHistory_ByteBudgetSumUsesCoveringIndex(t *testing.T) {
	_, db := newResponseHistoryRepo(t)
	plan := explainPlanDetail(t, db,
		"EXPLAIN QUERY PLAN SELECT COALESCE(SUM(stored_bytes), 0) FROM api_response_history")
	if !strings.Contains(plan, "COVERING INDEX api_response_history_bytes") {
		t.Errorf("query plan = %q, want it to use the covering index (an index-only scan), not a full table scan", plan)
	}
}

func TestGrpcHistory_ByteBudgetSumUsesCoveringIndex(t *testing.T) {
	repo := newGrpcHistoryRepo(t)
	plan := explainPlanDetail(t, repo.DB,
		"EXPLAIN QUERY PLAN SELECT COALESCE(SUM(stored_bytes), 0) FROM api_grpc_history")
	if !strings.Contains(plan, "COVERING INDEX api_grpc_history_bytes") {
		t.Errorf("query plan = %q, want it to use the covering index (an index-only scan), not a full table scan", plan)
	}
}
