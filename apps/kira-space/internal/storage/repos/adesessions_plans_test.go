package repos

import "testing"

func TestAdeSessionsHotPlans(t *testing.T) {
	db := corePlanDB(t)
	sessions := &AdeSessionsRepo{DB: db}
	checkPlans(t, db,
		planCase{"ade_sessions running TUI", sessions.runningTUIQuery(), "SCAN ade_sessions USING INDEX ade_sessions_running", false},
	)
}
