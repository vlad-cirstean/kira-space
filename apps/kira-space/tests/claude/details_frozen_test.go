package claude

// Types and tool texts of the v0.3.13 tools frozen arm T serves;
// testdata/details-bench/tools-baseline.json holds their schemas.

type frozenListTasksArgs struct {
	State string `json:"state,omitempty"`
}

type frozenChildTaskInfo struct {
	ID           string `json:"id"`
	Title        string `json:"title"`
	Kind         string `json:"kind"`
	Workflow     string `json:"workflow"`
	Status       string `json:"status"`
	Step         string `json:"step"`
	Finished     bool   `json:"finished"`
	Archived     bool   `json:"archived"`
	CreatedAt    string `json:"createdAt"`
	LastHandover string `json:"lastHandover"`
}

type frozenListTasksResult struct {
	Tasks []frozenChildTaskInfo `json:"tasks"`
	More  bool                  `json:"more,omitempty"`
}

type frozenTaskChainArgs struct {
	TaskID string `json:"taskId,omitempty"`
	Limit  int    `json:"limit,omitempty"`
	Before string `json:"before,omitempty"`
}

type frozenChainRow struct {
	ID         string `json:"id"`
	From       string `json:"from"`
	To         string `json:"to"`
	Source     string `json:"source"`
	State      string `json:"state"`
	Body       string `json:"body"`
	CreatedAt  string `json:"createdAt"`
	FromTaskID string `json:"fromTaskId,omitempty"`
}

type frozenTaskChainResult struct {
	Rows []frozenChainRow `json:"rows"`
	More bool             `json:"more,omitempty"`
	Next string           `json:"next,omitempty"`
}
