package repos

import (
	"strings"
	"testing"
)

func TestChangeRequestHotPlans(t *testing.T) {
	db := corePlanDB(t)
	crs := &GitHostChangeRequestsRepo{DB: db}
	byHead := crs.byHeadQuery("r", "o", "h")
	checkPlans(t, db,
		planCase{"change requests by head", byHead, "USING INDEX git_host_change_requests_head (repo_key=? AND head_owner=? AND head_ref=?)", false},
		planCase{"change requests open", crs.openQuery("r"), "USING INDEX git_host_change_requests_open (repo_key=?)", false},
	)
	// The index lacks the trailing tiebreak column (number), so a last-term sort of one range is
	// expected; a full sort is not.
	q, args := byHead.Build()
	if plan := planOf(t, db, q, args); strings.Contains(plan, "TEMP B-TREE FOR ORDER BY") {
		t.Errorf("change requests by head: plan %q sorts the whole result", plan)
	}
}
