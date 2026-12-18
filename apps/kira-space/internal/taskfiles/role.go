package taskfiles

// Role is who writes: an agent's writes land and stay attributed; Kira-owned files are restored.
type Role string

// Writer roles: a step agent (run or session), the task's orchestrator, the user and Kira.
const (
	RoleStep         Role = "step"
	RoleOrchestrator Role = "orchestrator"
	RoleUser         Role = "user"
	RoleKira         Role = "kira"
)

func (r Role) Agent() bool { return r == RoleStep || r == RoleOrchestrator }

type Op string

const (
	OpCreate Op = "create"
	OpEdit   Op = "edit"
	OpDelete Op = "delete"
)
