package adeflow

// Drop at v0.4.0: converts pre-v0.3.36 workflow YAML.

// StepKind is 'agent' | 'script' | 'review' | 'manual'.
type StepKind = string

type RunsOn = string

// Step kinds.
const (
	KindAgent  StepKind = "agent"
	KindScript StepKind = "script"
	KindReview StepKind = "review"
	KindManual StepKind = "manual"
)

// StepResult is one result a step may report through finish_step.
type StepResult struct {
	ID          string `json:"id"`
	OK          bool   `json:"ok"`
	Description string `json:"description"`
	Next        string `json:"next"`
	Loop        bool   `json:"loop"`
}

// WorkflowStep is one workflow step; fields of other kinds hold zero values.
type WorkflowStep struct {
	ID      string   `json:"id"`
	Name    string   `json:"name"`
	Kind    StepKind `json:"kind"`
	Status  string   `json:"status"`
	Skip    bool     `json:"skip"`
	Session bool     `json:"session"` // manual: open a Claude Code session
	Command string   `json:"command"` // script
	RunsOn  RunsOn   `json:"runsOn"`  // agent, script, review; '' on an outside-repo step
	// OutsideRepo runs the step once in the task folder, outside every repo.
	OutsideRepo bool         `json:"outsideRepo"`
	Before      string       `json:"before"` // 'auto' | 'approval'
	Results     []StepResult `json:"results"`
	// MaxReturns caps returns to this or an earlier step before the run stops; 0 means none (review
	// steps).
	MaxReturns   int      `json:"maxReturns"`
	Timeout      string   `json:"timeout"`
	Prompt       string   `json:"prompt"` // agent prompt; manual: first session message
	AllowedTools []string `json:"allowedTools"`
	// DbMcp gives the step's agent sessions the Kira Studio tools.
	DbMcp bool `json:"dbMcp"`
	// SmartScript runs the named smart script instead of Prompt; Params map names to values.
	SmartScript string              `json:"smartScript"`
	Params      map[string][]string `json:"params"`
	// Review marks steps that wait for the user instead of running an agent.
	Review *ReviewStepConfig `json:"review"`
	// Agent is the provider id for the step's new conversations; "" uses the Agent setting.
	Agent string `json:"agent"`
	// Use is the library step id ("" = inline); other fields hold the effective, overridden value.
	Use string `json:"use,omitempty"`
	// PromptExtra is workflow text appended to Prompt; set on a reference only.
	PromptExtra string `json:"promptExtra,omitempty"`
}

// Review step routes.
const (
	ReviewSendImplementer = "implementer"
	ReviewSendNew         = "new"
)

// ReviewStepConfig: Implementer names the earlier prompt step whose session takes comments; "" is
// the nearest.
type ReviewStepConfig struct {
	SendTo      string `json:"sendTo"` // ReviewSendImplementer | ReviewSendNew
	Implementer string `json:"implementer"`
}

type Workflow struct {
	ID    string         `json:"id"`
	Name  string         `json:"name"`
	Steps []WorkflowStep `json:"steps"`
}

// Result routes: a result's Next is one of these or a workflow step id.
const (
	RouteNext = "next"
	RouteEnd  = "end"
	RouteStop = "stop"
)

// Default result ids of a step that declares none.
const (
	ResultDone   = "done"
	ResultFailed = "failed"
)

const (
	// DefaultMaxReturns is the return limit of an automatic step that sets none.
	DefaultMaxReturns = 3
	MaxMaxReturns     = 10
)

// DefaultLimit is the return limit of a step that sets none; 0 is no limit.
func DefaultLimit(review bool) int {
	if review {
		return 0
	}
	return DefaultMaxReturns
}

// DefaultRoute is where a result goes when it names no route.
func DefaultRoute(ok bool) string {
	if ok {
		return RouteNext
	}
	return RouteStop
}

// DefaultResults are the results of a step that declares none: done goes on, failed stops the run.
func DefaultResults() []StepResult {
	return []StepResult{
		{ID: ResultDone, OK: true, Next: RouteNext},
		{ID: ResultFailed, Next: RouteStop},
	}
}
