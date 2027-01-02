package repos

import (
	"testing"

	"github.com/huandu/go-sqlbuilder"
)

func TestOpLogHotPlans(t *testing.T) {
	db := corePlanDB(t)
	oplog := &OpLogRepo{DB: db}
	category := func(c *sqlbuilder.Cond) string { return c.Equal("category", "git") }
	checkPlans(t, db,
		planCase{"op_log recent", oplog.recentQuery(10), "SCAN op_log USING INDEX op_log_started", true},
		planCase{"op_log prune by category", oplog.pruneCountQuery(category, 100), "USING COVERING INDEX op_log_category (category=?)", true},
	)
}
