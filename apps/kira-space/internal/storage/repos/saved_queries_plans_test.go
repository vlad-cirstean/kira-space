package repos

import "testing"

func TestSavedQueriesHotPlans(t *testing.T) {
	db := planDB(t)
	saved := &SavedQueriesRepo{DB: db}
	checkPlans(t, db,
		planCase{"saved queries list", saved.listByKindQuery("c", "p", "filter"), "USING INDEX connection_saved_queries_path (connection_id=? AND path=? AND kind=?)", true},
	)
}
