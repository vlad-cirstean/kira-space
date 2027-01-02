package repos

import "testing"

func TestAdeTaskHotPlans(t *testing.T) {
	db := corePlanDB(t)
	tasks := &AdeTaskRepo{DB: db}
	checkPlans(t, db,
		planCase{"ade task latest event", tasks.latestEventQuery("t"), "USING INDEX ade_task_events_task (task_id=?)", true},
		planCase{"ade task statuses", tasks.latestStatusesQuery([]string{"t1", "t2"}), "USING INDEX ade_task_events_task (task_id=?", false},
	)
}
