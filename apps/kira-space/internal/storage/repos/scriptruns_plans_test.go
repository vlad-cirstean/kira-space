package repos

import (
	"testing"

	"github.com/kirathecat/kira-studio/internal/scriptruns"
)

func TestScriptRunsHotPlans(t *testing.T) {
	db := corePlanDB(t)
	checkPlans(t, db,
		planCase{"script_runs recent", (&scriptruns.Repo{DB: db}).ListQuery(10), "SCAN script_runs USING INDEX script_runs_created", true},
	)
}
