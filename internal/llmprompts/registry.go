package llmprompts

// Text is a Go text/template: an entry without variables and fragments is literal and never parsed.

var (
	spaceApp  = []App{Space}
	studioApp = []App{Studio}
	bothApps  = []App{Studio, Space}
)

// Variables. Fields tagged prompt:"required" must appear in an edited template.

type CountVars struct {
	Count int `json:"count"`
}

type MaxVars struct {
	Max int `json:"max"`
}

type LimitVars struct {
	Default int `json:"default"`
	Max     int `json:"max"`
}

type ExecVars struct {
	Grammar string `json:"grammar" prompt:"required"`
	// Caps is the time cap of each CLI, from the registry.
	Caps string `json:"caps" prompt:"required"`
}

// SandboxNoteVars fills the sandbox note; Tools is true when the Kira git tools replace blocked
// shell git.
type SandboxNoteVars struct {
	Access   string   `json:"access"`
	Worktree string   `json:"worktree"`
	Read     []string `json:"read"`
	Network  bool     `json:"network"`
	Enforced bool     `json:"enforced"`
	Tools    bool     `json:"tools"`
}

// HostOpsVars fills the host ops fragment: the host's name and its work volume.
type HostOpsVars struct {
	Host string `json:"host"`
	Work string `json:"work"`
}

type ResultVar struct {
	ID          string `json:"id"`
	Description string `json:"description"`
	OK          bool   `json:"ok"`
}

// FinishVars fills the finish instruction; Implicit is true with no results beyond done and failed.
type FinishVars struct {
	Implicit bool `json:"implicit"`
	// Plain names the finish_step tool: a run without a Space grant has no state step.finish.
	Plain   bool        `json:"plain"`
	Results []ResultVar `json:"results"`
}

type StatusVars struct {
	Results []ResultVar `json:"results" prompt:"required"`
}

type RebaseStackVar struct {
	Name         string `json:"name"`
	Worktree     string `json:"worktree"`
	ParentRef    string `json:"parentRef"`
	ParentName   string `json:"parentName"`
	ParentBefore string `json:"parentBefore"`
}

// RebaseVars fills the rebase prompt; the caller sends none for an empty stack.
type RebaseVars struct {
	Repo      string           `json:"repo"`
	Onto      string           `json:"onto" prompt:"required"`
	Remote    string           `json:"remote"`
	Review    string           `json:"review"`
	Autostash bool             `json:"autostash"`
	Push      bool             `json:"push"`
	Stack     []RebaseStackVar `json:"stack" prompt:"required"`
}

// MergeVars fills the merge prompt: Branch merges into Target; Push asks for the push.
type MergeVars struct {
	Repo   string `json:"repo"`
	Branch string `json:"branch" prompt:"required"`
	Target string `json:"target" prompt:"required"`
	Remote string `json:"remote" prompt:"required"`
	Push   bool   `json:"push"`
}

// RepoLineVars is one repository of a launch message; ReadOnlyRoot makes it read-only.
type RepoLineVars struct {
	Repo         string `json:"repo"`
	Branch       string `json:"branch"`
	Worktree     string `json:"worktree"`
	Base         string `json:"base"`
	ReadOnlyRoot string `json:"readOnlyRoot"`
	// ChangeRequestURL is the branch's pull or merge request link, in review messages only.
	ChangeRequestURL string `json:"changeRequestURL"`
}

type HandoverBlockVars struct {
	Handover     string `json:"handover"`
	HandoverFrom string `json:"handoverFrom"`
}

// PassHandoverVars fills an orchestrator pass handover: the user's message and the previous final
// handover.
type PassHandoverVars struct {
	Message      string `json:"message"`
	Previous     string `json:"previous"`
	PreviousFrom string `json:"previousFrom"`
}

type JiraLineVars struct {
	JiraKey string `json:"jiraKey"`
	JiraURL string `json:"jiraURL"`
}

// StepVars fills the step prompt; Message and StepPrompt arrive substituted, and a non-empty
// Message replaces the header.
type StepVars struct {
	Title      string     `json:"title"`
	JiraKey    string     `json:"jiraKey"`
	JiraURL    string     `json:"jiraURL"`
	Repo       string     `json:"repo"`
	Branch     string     `json:"branch"`
	Worktree   string     `json:"worktree"`
	Outside    bool       `json:"outside"`
	StepNumber int        `json:"stepNumber"`
	StepCount  int        `json:"stepCount"`
	StepName   string     `json:"stepName"`
	StepPrompt string     `json:"stepPrompt"`
	Message    string     `json:"message"`
	Extra      string     `json:"extra"`
	Context    []string   `json:"context"`
	Finish     FinishVars `json:"finish"`
	// Notes, Handover and HandoverFrom arrive capped and outside Message, so a Run dialog edit
	// keeps them.
	Notes        string    `json:"notes"`
	Handover     string    `json:"handover"`
	HandoverFrom string    `json:"handoverFrom"`
	Files        FilesVars `json:"files"`
}

// FilesVars fills the task-files fragment; a zero value drops it (a board with no files root).
type FilesVars struct {
	Folder string `json:"folder"`
	// Draft is the step's handover draft path, set only while the step's route continues.
	Draft string `json:"draft"`
	Load  string `json:"load"`
	// Proofs are the task's proofs, one index line each, at most 5.
	Proofs []string `json:"proofs"`
}

// FolderVars fills the task folder rule; any vars with a Folder field fit.
type FolderVars struct {
	Folder string `json:"folder"`
}

// StopGateVars fills the reminder a step session gets when it stops with its step open.
type StopGateVars struct {
	Step string `json:"step"`
	Goal string `json:"goal"`
	// Phase is the picked playbook's phase of this step, DoneWhen its "Done when:" lines.
	Phase    string   `json:"phase"`
	DoneWhen []string `json:"doneWhen"`
	// Steps is the step's block of the canonical step text, with its open substeps.
	Steps string `json:"steps"`
	// Draft is the handover draft path.
	Draft string `json:"draft"`
}

// StepSentBackVars fills the line a step session gets when the orchestrator sends its step back.
type StepSentBackVars struct {
	Step   string `json:"step"`
	Reason string `json:"reason" prompt:"required"`
}

// StepFinishedVars fills the message the orchestrator gets when a step session finishes.
type StepFinishedVars struct {
	Step    string `json:"step"`
	Outcome string `json:"outcome"`
	Reason  string `json:"reason"`
	// Handover is the step's draft text, "" when none.
	Handover string `json:"handover"`
}

// ReminderVars fills the post-compaction reminder.
type ReminderVars struct {
	Folder string `json:"folder"`
	// Steps is the live step list; empty when the task has none.
	Steps string `json:"steps"`
}

// ManualVars fills the manual step message; StepPrompt arrives substituted, Notes capped.
type ManualVars struct {
	StepName string         `json:"stepName"`
	Title    string         `json:"title"`
	JiraKey  string         `json:"jiraKey"`
	JiraURL  string         `json:"jiraURL"`
	Notes    string         `json:"notes"`
	Repos    []RepoLineVars `json:"repos"`
	// Folder is the task folder, shown while the task has no repo.
	Folder     string `json:"folder"`
	Outside    bool   `json:"outside"`
	StepPrompt string `json:"stepPrompt"`
	// Handover is what the previous stage left, HandoverFrom its stage name; both capped.
	Handover     string    `json:"handover"`
	HandoverFrom string    `json:"handoverFrom"`
	Files        FilesVars `json:"files"`
}

type ReviewVars struct {
	Title        string         `json:"title"`
	JiraKey      string         `json:"jiraKey"`
	JiraURL      string         `json:"jiraURL"`
	Notes        string         `json:"notes"`
	Repos        []RepoLineVars `json:"repos"`
	Handover     string         `json:"handover"`
	HandoverFrom string         `json:"handoverFrom"`
	Files        FilesVars      `json:"files"`
}

// StartVars fills the Start message; StepName is empty when the workflow has no open step.
type StartVars struct {
	Title        string    `json:"title"`
	JiraKey      string    `json:"jiraKey"`
	JiraURL      string    `json:"jiraURL"`
	Repo         string    `json:"repo"`
	Branch       string    `json:"branch"`
	Worktree     string    `json:"worktree"`
	ReadOnlyRoot string    `json:"readOnlyRoot"`
	StepName     string    `json:"stepName"`
	Context      []string  `json:"context"`
	Handover     string    `json:"handover"`
	HandoverFrom string    `json:"handoverFrom"`
	Files        FilesVars `json:"files"`
}

type RebaseContextVars struct {
	Branch  string `json:"branch"`
	Outcome string `json:"outcome"`
	Reason  string `json:"reason"`
	RunID   string `json:"runID" prompt:"required"`
}

type KiraRequestVars struct {
	Request   string `json:"request" prompt:"required"`
	Branch    string `json:"branch" prompt:"required"`
	Body      string `json:"body"`
	Conflicts string `json:"conflicts"`
	Operation string `json:"operation"`
	Tried     string `json:"tried"`
}

type ReviewCommentVar struct {
	ID    string `json:"id"`
	Kind  string `json:"kind"`
	Path  string `json:"path"`
	Lines string `json:"lines"`
	Body  string `json:"body"`
	// Uncommitted marks a comment written against worktree content no commit holds yet.
	Uncommitted bool `json:"uncommitted"`
	// Stale marks lines no longer found in the code (rebased away or deleted): Lines are where the
	// comment was written.
	Stale bool `json:"stale"`
}

type ReviewRoundVars struct {
	Title    string             `json:"title"`
	JiraKey  string             `json:"jiraKey"`
	JiraURL  string             `json:"jiraURL"`
	Repo     string             `json:"repo"`
	Branch   string             `json:"branch"`
	Base     string             `json:"base"`
	Worktree string             `json:"worktree"`
	Round    int                `json:"round"`
	Comments []ReviewCommentVar `json:"comments"`
	// ChangeRequestURL is the branch's pull or merge request link, in the round message only.
	ChangeRequestURL string `json:"changeRequestURL"`
}

type PanelForwardItemVar struct {
	Label string `json:"label"`
	Diff  string `json:"diff"`
}

type PanelForwardVars struct {
	Items []PanelForwardItemVar `json:"items"`
}

type ResumeVars struct {
	App string `json:"app" prompt:"required"`
}

type SendBackVars struct {
	From   string `json:"from"`
	Branch string `json:"branch"`
	Reason string `json:"reason" prompt:"required"`
}

func arg[V any](parent ID, field string, apps []App, applies Applies, text string, example V) Prompt[V] {
	return define(Entry{
		ID: ID(string(parent) + ".arg." + field), Kind: KindArgument, Apps: apps, Parent: parent,
		Field: field, Name: field, Applies: applies, Default: text,
	}, example)
}

// The space.rule.* fragments state each rule an agent gets once; every composite that needs a rule
// includes its fragment (TestOneRuleSource keeps the phrases out of the others).
var SpaceRuleGitLocal = define(Entry{
	ID: "space.rule.gitLocal", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.spaceRuleGitLocal.title",
	PurposeKey: "llmPrompts.entry.spaceRuleGitLocal.description",
	UsedByKey:  "llmPrompts.entry.spaceRuleGitLocal.usedBy.body",
	Default:    `Git: run local git in Bash in your worktree (commit, amend, reset, rebase -i, cherry-pick, stash).`,
}, NoVars{})

var SpaceRuleGitBookkeeping = define(Entry{
	ID: "space.rule.gitBookkeeping", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.spaceRuleGitBookkeeping.title",
	PurposeKey: "llmPrompts.entry.spaceRuleGitBookkeeping.description",
	UsedByKey:  "llmPrompts.entry.spaceRuleGitBookkeeping.usedBy.body",
	Default:    `Worktrees and branches only through state: worktree.add, branch.switch, branch.rename, worktree.remove. Never git worktree, switch, checkout -b or branch -m in Bash.`,
}, NoVars{})

var SpaceRuleGitNetwork = define(Entry{
	ID: "space.rule.gitNetwork", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.spaceRuleGitNetwork.title",
	PurposeKey: "llmPrompts.entry.spaceRuleGitNetwork.description",
	UsedByKey:  "llmPrompts.entry.spaceRuleGitNetwork.usedBy.body",
	Default:    `fetch, pull --ff-only, push, push --force-with-lease (asks the user), clone, ls-remote: exec tool, else state remote.fetch, branch.push. Not in Bash.`,
}, NoVars{})

var SpaceRuleRebaseBase = define(Entry{
	ID: "space.rule.rebaseBase", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.spaceRuleRebaseBase.title",
	PurposeKey: "llmPrompts.entry.spaceRuleRebaseBase.description",
	UsedByKey:  "llmPrompts.entry.spaceRuleRebaseBase.usedBy.body",
	Default:    `After you rebase onto another branch, call state branch.base; Kira never detects it.`,
}, NoVars{})

var SpaceRuleFinish = define(Entry{
	ID: "space.rule.finish", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.spaceRuleFinish.title",
	PurposeKey: "llmPrompts.entry.spaceRuleFinish.description",
	UsedByKey:  "llmPrompts.entry.spaceRuleFinish.usedBy.body",
	Default:    `Write your handover draft first, then call state step.finish once, status "done" when the work is complete.`,
}, NoVars{})

var SpaceRuleFolder = define(Entry{
	ID: "space.rule.folder", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.spaceRuleFolder.title",
	PurposeKey: "llmPrompts.entry.spaceRuleFolder.description",
	UsedByKey:  "llmPrompts.entry.spaceRuleFolder.usedBy.body",
	Default:    `This task's Details files live in {{.Folder}}; see README.md there for the format. Kira applies your edits on save; read state.yaml fileErrors after each edit.`,
}, FolderVars{Folder: "/home/me/.kira-space/tasks/t1"})

var SpaceRuleLinks = define(Entry{
	ID: "space.rule.links", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.spaceRuleLinks.title",
	PurposeKey: "llmPrompts.entry.spaceRuleLinks.description",
	UsedByKey:  "llmPrompts.entry.spaceRuleLinks.usedBy.body",
	Default:    `List each PR, issue, deployment or doc you create in links.yaml.`,
}, NoVars{})

var HeadlessFinishStepSuffix = define(Entry{
	ID: "headless.finishStep.suffix", Kind: KindSuffix, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.headlessFinishStepSuffix.title",
	PurposeKey: "llmPrompts.entry.headlessFinishStepSuffix.description",
	UsedByKey:  "llmPrompts.entry.headlessFinishStepSuffix.usedBy.body",
	Default:    `{{if .Implicit}}When this step is done, call {{if .Plain}}finish_step with status "done"{{else}}state with action step.finish and args status "done"{{end}}. If it failed, use status "failed", what failed and the reason. If you need a decision from me, use status "needs_input" and your question.{{else}}When this step ends, call {{if .Plain}}finish_step once with status one of: {{else}}state with action step.finish once, args status one of: {{end}}{{range $i, $r := .Results}}{{if $i}}, {{end}}{{$r.ID}} ({{if $r.OK}}ok{{else}}not ok{{end}}{{if $r.Description}}: {{$r.Description}}{{end}}){{end}}. For a not-ok status add the reason. If you need a decision from me, use status "needs_input" with your question.{{end}}{{if not .Plain}} Write a proof for any checkable result before finishing.{{end}}`,
}, FinishVars{Implicit: true, Results: []ResultVar{{ID: "done", OK: true}, {ID: "failed"}}})

var HeadlessSpaceSuffix = define(Entry{
	ID: "headless.space.suffix", Kind: KindSuffix, Apps: spaceApp, Applies: NextCall,
	TitleKey:          "llmPrompts.entry.headlessSpaceSuffix.title",
	PurposeKey:        "llmPrompts.entry.headlessSpaceSuffix.description",
	UsedByKey:         "llmPrompts.entry.headlessSpaceSuffix.usedBy.body",
	RequiredFragments: []ID{"space.rule.gitLocal", "space.rule.rebaseBase", "space.rule.gitBookkeeping", "space.rule.gitNetwork"},
	Default: `{{template "space.rule.gitLocal"}}
{{template "space.rule.rebaseBase"}}
{{template "space.rule.gitBookkeeping"}}
{{template "space.rule.gitNetwork"}}
Your working directory may be a repo root: read it, change nothing there.`,
}, NoVars{})

var HeadlessSpaceFiles = define(Entry{
	ID: "headless.space.files", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:          "llmPrompts.entry.headlessSpaceFiles.title",
	PurposeKey:        "llmPrompts.entry.headlessSpaceFiles.description",
	UsedByKey:         "llmPrompts.entry.headlessSpaceFiles.usedBy.body",
	RequiredFragments: []ID{"space.rule.folder"},
	Default: `{{template "space.rule.folder" .}}{{if .Draft}} Write your handover to {{.Draft}} before you finish.{{end}}{{range $i, $p := .Proofs}}
{{if eq $i 0}}Proofs: {{else}}  {{end}}{{$p}}{{end}}{{if .Load}} {{.Load}}{{end}}`,
}, FilesVars{Folder: "/home/me/.kira-space/tasks/t1", Draft: "handovers/draft-implement.md", Load: `Load the tools first: ToolSearch with query "select:mcp__kira-space__state".`})

var HeadlessSandboxNote = define(Entry{
	ID: "headless.sandbox.note", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:          "llmPrompts.entry.headlessSandboxNote.title",
	PurposeKey:        "llmPrompts.entry.headlessSandboxNote.description",
	UsedByKey:         "llmPrompts.entry.headlessSandboxNote.usedBy.body",
	RequiredFragments: []ID{"space.rule.gitNetwork"},
	Default: `Sandbox{{if not .Enforced}} (declared, not enforced){{end}}: {{if eq .Access "write"}}write only in {{.Worktree}} and $TMPDIR{{else}}read only; write only in $TMPDIR{{end}}.{{range .Read}}
Read also: {{.}}{{end}}{{if not .Network}}
Network: Claude API only.{{end}}{{if .Tools}}
No git stash in Bash. {{template "space.rule.gitNetwork"}}{{end}}
"Operation not permitted" means the sandbox blocked it. Do not retry. Finish with status failed (state step.finish, or finish_step); name the path in reason.`,
}, SandboxNoteVars{
	Access: "write", Worktree: "/work/kira-space/feat-login", Read: []string{"/work/specs"}, Network: false, Enforced: true, Tools: true,
})

var HostOps = define(Entry{
	ID: "host.ops", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.hostOps.title",
	PurposeKey: "llmPrompts.entry.hostOps.description",
	UsedByKey:  "llmPrompts.entry.hostOps.usedBy.body",
	Default: `You run inside the Docker host "{{.Host}}", not on the user's machine.
Runs here, no network credentials: git commit, branch, diff, log, rebase; files under {{.Work}}.
Routed through the user's Kira desktop (prints each step, exits non-zero on failure):
  kira-git push [branch]   push your branch to origin
  kira-git pull            fetch origin and fast-forward this worktree
  kira-git fetch           fetch origin
  kira-git status          queued and finished routed ops
Plain git push and git pull have no credentials here and fail; use kira-git.
If the desktop is offline, kira-git queues the op, prints "desktop offline, queued as op <id>" and exits 75. Kira MCP and database tools answer "Kira desktop offline" until it returns.`,
}, HostOpsVars{Host: "dev-box", Work: "/kira/work"})

var HeadlessRebaseReportSuffix = define(Entry{
	ID: "headless.rebase.reportSuffix", Kind: KindSuffix, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.headlessRebaseReportSuffix.title",
	PurposeKey: "llmPrompts.entry.headlessRebaseReportSuffix.description",
	UsedByKey:  "llmPrompts.entry.headlessRebaseReportSuffix.usedBy.body",
	Default:    `Run git only with the git tool: pass the worktree path from the list above and the words after git as args. No shell. When finished, call finish_step. status "done" only when every branch above is rebased and no rebase is in progress. status "failed" with reason, conflictedFiles, lastGitError and tried when you could not finish; leave a rebase in progress only when you could not resolve it, and say so. status "needs_input" with your question when you need a decision. Kira Space checks the result in git.`,
}, NoVars{})

var HeadlessScriptReportSuffix = define(Entry{
	ID: "headless.script.reportSuffix", Kind: KindSuffix, Apps: bothApps, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.headlessScriptReportSuffix.title",
	PurposeKey: "llmPrompts.entry.headlessScriptReportSuffix.description",
	UsedByKey:  "llmPrompts.entry.headlessScriptReportSuffix.usedBy.body",
	Default:    `When finished, call finish_step (or state with action step.finish, when finish_step is not listed) with status "done" and a one-line reason. If you could not finish, use status "failed" and the reason. If you need a decision, use status "needs_input" and your question.`,
}, NoVars{})

var HeadlessSpaceInstructions = define(Entry{
	ID: "headless.space.instructions", Kind: KindInstructions, Apps: spaceApp, Applies: NextCall,
	TitleKey:          "llmPrompts.entry.headlessSpaceInstructions.title",
	PurposeKey:        "llmPrompts.entry.headlessSpaceInstructions.description",
	UsedByKey:         "llmPrompts.entry.headlessSpaceInstructions.usedBy.body",
	RequiredFragments: []ID{"space.rule.finish", "space.rule.gitBookkeeping"},
	Default: `Kira tracks this task through the state tool and the task folder.
{{template "space.rule.finish"}}
Call state repo.declare before your first git command in a repo that state.yaml repos does not list.
{{template "space.rule.gitBookkeeping"}}
Bad call: the reply's fix field holds the exact call to send.`,
}, NoVars{})

var HeadlessToolFinishStep = define(Entry{
	ID: "headless.tool.finish_step", Kind: KindTool, Apps: bothApps, Applies: NextCall, Name: "finish_step",
	Default: `Report how this pipeline step ended. Call it exactly once, as the last action.`,
}, NoVars{})

var (
	_ = arg(HeadlessToolFinishStep.id, "status", bothApps, NextCall,
		`How the step ended. {{range .Results}}{{.ID}} ({{if .OK}}ok{{else}}not ok{{end}}{{if .Description}}: {{.Description}}{{end}}). {{end}}needs_input when the user must decide.`,
		StatusVars{Results: []ResultVar{{ID: "done", OK: true}, {ID: "failed"}}})
	_ = arg(HeadlessToolFinishStep.id, "reason", bothApps, NextCall, `Why it failed, or what you need. Required when status is not ok or needs_input.`, NoVars{})
	_ = arg(HeadlessToolFinishStep.id, "conflictedFiles", bothApps, NextCall, `Files that still conflict, relative to the repo.`, NoVars{})
	_ = arg(HeadlessToolFinishStep.id, "lastGitError", bothApps, NextCall, `Last git error output you saw.`, NoVars{})
	_ = arg(HeadlessToolFinishStep.id, "tried", bothApps, NextCall, `What you tried before giving up.`, NoVars{})
)

var HeadlessFinishStepAck = define(Entry{
	ID: "headless.finishStep.ack", Kind: KindToolResult, Apps: bothApps, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.headlessFinishStepAck.title",
	PurposeKey: "llmPrompts.entry.headlessFinishStepAck.description",
	UsedByKey:  "llmPrompts.entry.headlessFinishStepAck.usedBy.body",
	Default:    `Recorded. Stop now.`,
}, NoVars{})

// HeadlessToolState describes the state tool; each granted action adds its own HeadlessStateAction*
// line.
var HeadlessToolState = define(Entry{
	ID: "headless.tool.state", Kind: KindTool, Apps: spaceApp, Applies: NextCall, Name: "state",
	Default: `Task state changes: pick action; fields go in args. Waits end within 10 minutes. Item status: done, pending, waiting, denied, failed or invalid (has fix).`,
}, NoVars{})

var (
	_ = arg(HeadlessToolState.id, "action", spaceApp, NextCall, `Action name.`, NoVars{})
	_ = arg(HeadlessToolState.id, "args", spaceApp, NextCall, `Action fields, an object.`, NoVars{})
)

func defineStateAction(name, text string) Prompt[NoVars] {
	return define(Entry{
		ID: ID("headless.tool.state.action." + name), Kind: KindTool, Apps: spaceApp, Applies: NextCall,
		Name: name, Default: text,
	}, NoVars{})
}

// The state action lines: one entry per action, named in a grant's state description.
var (
	HeadlessStateRepoDeclare     = defineStateAction("repo.declare", `repo.declare: {repos}: declare a repo state.yaml repos lacks before git in it.`)
	HeadlessStateWorktreeAdd     = defineStateAction("worktree.add", `worktree.add: {repo?, branch, base?}: new worktree; base creates the branch, else it must exist. Reply: path.`)
	HeadlessStateBranchSwitch    = defineStateAction("branch.switch", `branch.switch: {worktree?, branch, base?}: switch a worktree's branch (default yours); base creates it.`)
	HeadlessStateBranchRename    = defineStateAction("branch.rename", `branch.rename: {repo?, branch?, name}: rename your branch.`)
	HeadlessStateWorktreeRemove  = defineStateAction("worktree.remove", `worktree.remove: {worktree}: remove a finished worktree; branch stays. Refused if dirty or in use.`)
	HeadlessStateOperationCancel = defineStateAction("operation.cancel", `operation.cancel: {opId}: stop a running operation (state.yaml operations).`)
	HeadlessStateRemoteFetch     = defineStateAction("remote.fetch", `remote.fetch: {remote?}: call instead of git fetch.`)
	HeadlessStateBranchPush      = defineStateAction("branch.push", `branch.push: {force?}: call instead of git push.`)
	HeadlessStateBranchBase      = defineStateAction("branch.base", `branch.base: {repo?, branch?, base}: record the base after a rebase onto another branch; Kira checks the branch holds base.`)
	HeadlessStateReviewReply     = defineStateAction("review.reply", `review.reply: {id, reply, resolved?}: answer one review comment.`)
	HeadlessStateStepFinish      = defineStateAction("step.finish", `step.finish: {status, name?, reason?, conflictedFiles?, lastGitError?, tried?}: ends your step; applies file edits first. Status: see step prompt, or skipped with reason. name: other step.`)
	HeadlessStateStepsSet        = defineStateAction("steps.set", `steps.set: {steps: [{name, goal?, onFail?, state?, reason?, steps?}]}: replace the list (yours: your step's substeps). Keep every entry; drop = skipped + reason.`)
	HeadlessStateStepEnter       = defineStateAction("step.enter", `step.enter: {name}: mark the step you work on now. A move off the list order: use step.goto.`)
	HeadlessStateStepDecide      = defineStateAction("step.decide", `step.decide: {name, decision, reason}: answer a finished step: accept, sendBack, skip or divergence; logged.`)
	HeadlessStateStepGoto        = defineStateAction("step.goto", `step.goto: {to, reason}: move to any step, back or sideways; the move and reason are logged.`)
	HeadlessStateWorkflowPick    = defineStateAction("workflow.pick", `workflow.pick: {workflow, reason}: record the playbook you follow; Kira does not look it up.`)
	HeadlessStateStatusSet       = defineStateAction("status.set", `status.set: {status, reason?}: set the task status, an id or name from the board's list.`)
	HeadlessStateNoteAdd         = defineStateAction("note.add", `note.add: {text}: add a task note the user sees.`)
	HeadlessStateAgentSpawn      = defineStateAction("agent.spawn", `agent.spawn: {name, prompt, repo|worktree, provider?, model?, effort?}: start a named agent there; omitted = defaults. Reach it with message.send.`)
	HeadlessStateMessageSend     = defineStateAction("message.send", `message.send: {to, text}: to orchestrator, user or an agent name; delivered at its next turn end.`)
)

var HeadlessArtifactsHeader = define(Entry{
	ID: "headless.artifacts.header", Kind: KindToolResult, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.headlessArtifactsHeader.title",
	PurposeKey: "llmPrompts.entry.headlessArtifactsHeader.description",
	UsedByKey:  "llmPrompts.entry.headlessArtifactsHeader.usedBy.body",
	Default:    `Every artifact of this task. Name them in your final message to the user.`,
}, NoVars{})

var HeadlessArtifactsMore = define(Entry{
	ID: "headless.artifacts.more", Kind: KindToolResult, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.headlessArtifactsMore.title",
	PurposeKey: "llmPrompts.entry.headlessArtifactsMore.description",
	UsedByKey:  "llmPrompts.entry.headlessArtifactsMore.usedBy.body",
	Default:    `{{.Count}} more artifacts not shown.`,
}, CountVars{Count: 1})

var HeadlessArtifactsUnavailable = define(Entry{
	ID: "headless.artifacts.unavailable", Kind: KindToolResult, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.headlessArtifactsUnavailable.title",
	PurposeKey: "llmPrompts.entry.headlessArtifactsUnavailable.description",
	UsedByKey:  "llmPrompts.entry.headlessArtifactsUnavailable.usedBy.body",
	Default:    `Artifacts could not be listed.`,
}, NoVars{})

var HeadlessToolGit = define(Entry{
	ID: "headless.tool.git", Kind: KindTool, Apps: spaceApp, Applies: NextCall, Name: "git",
	Default: `Run git in a worktree named in the prompt. Allowed: status, diff, log, show, rev-parse, merge-base, ls-files, fetch <remote>, rebase (not interactive), add, rm, checkout --ours|--theirs -- <path>, and push --force-with-lease when the prompt asks for it. Options outside those shapes are refused. Put paths after a "--" entry.`,
}, NoVars{})

var (
	_ = arg(HeadlessToolGit.id, "worktree", spaceApp, NextCall, `A worktree path named in the prompt.`, NoVars{})
	_ = arg(HeadlessToolGit.id, "args", spaceApp, NextCall, `Words after git, one per entry, such as ["rebase","--continue"]. Paths go after a "--" entry.`, NoVars{})
)

var HeadlessToolCreateTask = define(Entry{
	ID: "headless.tool.create_task", Kind: KindTool, Apps: spaceApp, Applies: NextCall, Name: "create_task",
	Default: `Ask the user to approve a new child task; waits for the answer. The brief is the child's first handover. Child tasks cannot create tasks. Every call waits for the user, so ask for what you need in one call. Outcome: created, denied, timeout or failed. Read children in state.yaml (chain) and their folders; you are not woken when a child finishes.`,
}, NoVars{})

var (
	_ = arg(HeadlessToolCreateTask.id, "title", spaceApp, NextCall, `Child task title, 1 to 200 characters.`, NoVars{})
	_ = arg(HeadlessToolCreateTask.id, "workflow", spaceApp, NextCall, `Workflow id or name. It must exist and have a step.`, NoVars{})
	_ = arg(HeadlessToolCreateTask.id, "repos", spaceApp, NextCall, `Repos of the child, 0 to {{.Max}}. Each gets a branch slot the child names later.`, MaxVars{Max: 10})
	_ = arg(HeadlessToolCreateTask.id, "repos.repo", spaceApp, NextCall, `Repo: nickname, name or code repo id, from state.yaml.`, NoVars{})
	_ = arg(HeadlessToolCreateTask.id, "repos.base", spaceApp, NextCall, `Ref the child's branch starts from, such as main. Default: the repo's default branch.`, NoVars{})
	_ = arg(HeadlessToolCreateTask.id, "brief", spaceApp, NextCall, `What the child must do, what it needs to know and what to hand back. Markdown, at most {{.Max}} bytes.`, MaxVars{Max: 16384})
)

var AdeRebasePrompt = define(Entry{
	ID: "ade.rebase.prompt", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeRebasePrompt.title",
	PurposeKey: "llmPrompts.entry.adeRebasePrompt.description",
	UsedByKey:  "llmPrompts.entry.adeRebasePrompt.usedBy.body",
	Default: `{{if .Stack}}Rebase {{(index .Stack 0).Name}} (repo {{.Repo}}) onto {{.Onto}}{{if gt (len .Stack) 1}}, then restack branches built on it{{end}}:
{{range $i, $s := .Stack}}{{inc $i}}. In {{$s.Worktree}}: {{if $i}}git rebase {{if $.Autostash}}--autostash {{end}}--onto {{$s.ParentName}} {{$s.ParentBefore}}
{{else}}{{if $.Remote}}git fetch {{$.Remote}}, then {{end}}git rebase {{if $.Autostash}}--autostash {{end}}{{$s.ParentRef}}
{{end}}{{end}}{{if .Review}}Do not modify {{.Review}}.
{{end}}Resolve conflicts by editing files, then git add and git rebase --continue.
{{if .Push}}Then push each rebased branch with git push --force-with-lease.{{else}}Do not push.{{end}}{{end}}`,
}, RebaseVars{
	Repo: "kira-space", Onto: "origin/main", Remote: "origin", Autostash: true,
	Stack: []RebaseStackVar{
		{Name: "feat/a", Worktree: "/work/kira-space/feat-a", ParentRef: "origin/main"},
		{Name: "feat/b", Worktree: "/work/kira-space/feat-b", ParentRef: "feat/a", ParentName: "feat/a", ParentBefore: "1a2b3c4"},
	},
})

var AdeMergePrompt = define(Entry{
	ID: "ade.merge.prompt", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeMergePrompt.title",
	PurposeKey: "llmPrompts.entry.adeMergePrompt.description",
	UsedByKey:  "llmPrompts.entry.adeMergePrompt.usedBy.body",
	Default: `Merge {{.Branch}} into {{.Target}} (repo {{.Repo}}). Fetch and push go through the exec tool; merge in Bash.
1. exec: git fetch {{.Remote}}
2. Use the worktree of {{.Target}} from git worktree list. If none: state worktree.add with branch {{.Target}}.
3. In it, in Bash: git merge --ff-only {{.Remote}}/{{.Target}}, then git merge {{.Branch}}
Resolve conflicts by editing files, then git add and git commit.
{{if .Push}}Then push through exec: git push {{.Remote}} {{.Target}}{{else}}Do not push.{{end}}
If anything is unclear, ask me before changing anything.`,
}, MergeVars{Repo: "kira-space", Branch: "feat/login", Target: "develop", Remote: "origin", Push: true})

var AdeStepPrompt = define(Entry{
	ID: "ade.step.prompt", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:          "llmPrompts.entry.adeStepPrompt.title",
	PurposeKey:        "llmPrompts.entry.adeStepPrompt.description",
	UsedByKey:         "llmPrompts.entry.adeStepPrompt.usedBy.body",
	RequiredFragments: []ID{"headless.finishStep.suffix"},
	Default: `{{if .Message}}{{.Message}}{{else}}Task: {{.Title}}
{{if .JiraKey}}{{template "ade.jiraLine" .}}
{{end}}{{if .Repo}}- Repo: {{.Repo}} · Branch: {{.Branch}} · Worktree: {{.Worktree}}{{else if .Outside}}- Outside the repos. Folder: {{.Worktree}}.{{else}}- No repo yet. Folder: {{.Worktree}}. Pick repos and branches with the Kira Space tools.{{end}}
Step {{.StepNumber}}/{{.StepCount}}: {{.StepName}}{{if .StepPrompt}}
{{.StepPrompt}}{{end}}{{end}}{{if .Extra}}

{{.Extra}}{{end}}{{if .Context}}

{{join .Context "\n"}}{{end}}{{if .Notes}}

- Notes: {{.Notes}}{{end}}{{if .Handover}}

{{template "ade.handoverBlock" .}}{{end}}

{{template "headless.space.suffix"}}{{if .Files.Folder}}
{{template "headless.space.files" .Files}}{{end}}

{{template "headless.finishStep.suffix" .Finish}}
`,
}, StepVars{
	Title: "Add login form", JiraKey: "KIRA-42", JiraURL: "https://jira.example.com/browse/KIRA-42",
	Repo: "kira-space", Branch: "feat/login", Worktree: "/work/kira-space/feat-login",
	StepNumber: 2, StepCount: 5, StepName: "Implement", StepPrompt: "Implement the task in the worktree.",
	Context: []string{}, Finish: FinishVars{Implicit: true, Results: []ResultVar{{ID: "done", OK: true}, {ID: "failed"}}},
	Notes: "Check the error states.", Handover: "Form wired; validation still missing.", HandoverFrom: "Design",
})

var AdeManualMessage = define(Entry{
	ID: "ade.manual.message", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeManualMessage.title",
	PurposeKey: "llmPrompts.entry.adeManualMessage.description",
	UsedByKey:  "llmPrompts.entry.adeManualMessage.usedBy.body",
	Default: `{{.StepName}}: {{.Title}}{{if .JiraKey}}
{{template "ade.jiraLine" .}}{{end}}{{range .Repos}}
{{template "ade.repoLine" .}}{{end}}{{if .Outside}}
- Outside the repos. Folder: {{.Folder}}.{{else if not .Repos}}
- No repo yet. Folder: {{.Folder}}. Pick repos and branches with the Kira Space tools.{{end}}{{if .Notes}}
- Notes: {{.Notes}}{{end}}{{if .StepPrompt}}
{{.StepPrompt}}{{end}}{{if .Handover}}
{{template "ade.handoverBlock" .}}{{end}}
{{template "headless.space.suffix"}}{{if .Files.Folder}}
{{template "headless.space.files" .Files}}{{end}}{{if not .Files.Draft}}
{{template "ade.handoverLine"}}{{end}}`,
}, ManualVars{
	StepName: "Review", Title: "Add login form", JiraKey: "KIRA-42", JiraURL: "https://jira.example.com/browse/KIRA-42",
	Notes: "Check the error states.", StepPrompt: "Check kira-space on feat/login.",
	Handover: "Form wired; validation still missing.", HandoverFrom: "Implement",
	Repos: []RepoLineVars{
		{Repo: "kira-space", Branch: "feat/login", Worktree: "/work/kira-space/feat-login", Base: "main"},
		{Repo: "docs", ReadOnlyRoot: "/repos/docs"},
	},
})

var AdeManualSandboxNote = define(Entry{
	ID: "ade.manual.sandboxNote", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeManualSandboxNote.title",
	PurposeKey: "llmPrompts.entry.adeManualSandboxNote.description",
	UsedByKey:  "llmPrompts.entry.adeManualSandboxNote.usedBy.body",
	Default: `Sandbox{{if not .Enforced}} (declared, not enforced){{end}}: {{if eq .Access "write"}}write only in {{.Worktree}} and $TMPDIR{{else}}read only; write only in $TMPDIR{{end}}.{{range .Read}}
Read also: {{.}}{{end}}{{if not .Network}}
Network: Claude API only.{{end}}
No git push or fetch here; the user pushes from Kira Space.
"Operation not permitted" means the sandbox blocked it. Do not retry. Tell the user the path.`,
}, SandboxNoteVars{
	Access: "write", Worktree: "/work/kira-space/feat-login", Read: []string{"/work/specs"}, Network: false, Enforced: true,
})

var AdeReviewMessage = define(Entry{
	ID: "ade.review.message", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeReviewMessage.title",
	PurposeKey: "llmPrompts.entry.adeReviewMessage.description",
	UsedByKey:  "llmPrompts.entry.adeReviewMessage.usedBy.body",
	Default: `Task: {{.Title}}{{if .JiraKey}}
{{template "ade.jiraLine" .}}{{end}}{{if .Notes}}
- Notes: {{.Notes}}{{end}}{{range .Repos}}
{{if .ReadOnlyRoot}}- {{.Repo}}: read only, in {{.ReadOnlyRoot}}{{else}}- {{.Repo}}: {{.Branch}} (base {{.Base}}) worktree {{.Worktree}}{{end}}{{if .ChangeRequestURL}}, PR {{.ChangeRequestURL}}{{end}}{{end}}
I review these branches in Kira Space and will ask questions about them. Answer from the code; change files only when I ask.{{if .Handover}}
{{template "ade.handoverBlock" .}}{{end}}
{{template "headless.space.suffix"}}{{if .Files.Folder}}
{{template "headless.space.files" .Files}}{{end}}{{if not .Files.Draft}}
{{template "ade.handoverLine"}}{{end}}`,
}, ReviewVars{
	Title: "Add login form", JiraKey: "KIRA-42", JiraURL: "https://jira.example.com/browse/KIRA-42",
	Notes: "Check the error states.", Handover: "Form wired; validation still missing.", HandoverFrom: "Implement",
	Repos: []RepoLineVars{
		{Repo: "kira-space", Branch: "feat/login", Worktree: "/work/kira-space/feat-login", Base: "main", ChangeRequestURL: "https://github.com/acme/kira-space/pull/42"},
		{Repo: "docs", ReadOnlyRoot: "/repos/docs"},
	},
})

var reviewRoundExample = ReviewRoundVars{
	Title: "Add login form", JiraKey: "KIRA-42", JiraURL: "https://jira.example.com/browse/KIRA-42",
	Repo: "kira-space", Branch: "feat/login", Base: "main", Worktree: "/work/kira-space/feat-login", Round: 1,
	ChangeRequestURL: "https://github.com/acme/kira-space/pull/42",
	Comments: []ReviewCommentVar{
		{ID: "3", Kind: "change", Path: "src/login.ts", Lines: "12-14", Body: "Rename this to isValid."},
		{ID: "4", Kind: "question", Path: "src/login.ts", Lines: "30", Body: "Why retry twice?"},
		{ID: "5", Kind: "change", Path: "src/login.ts", Lines: "41", Body: "Drop this log line.", Uncommitted: true},
	},
}

var AdeReviewComments = define(Entry{
	ID: "ade.review.comments", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeReviewComments.title",
	PurposeKey: "llmPrompts.entry.adeReviewComments.description",
	UsedByKey:  "llmPrompts.entry.adeReviewComments.usedBy.body",
	Default: `{{range .Comments}}id {{.ID}} {{.Kind}} {{.Path}}:{{.Lines}}{{if .Uncommitted}} (uncommitted){{end}}{{if .Stale}} (code moved or removed; locate by the text){{end}}
{{.Body}}
{{end}}Per comment, call state review.reply once.
change: make the change, commit it, reply what changed, resolved true.
question: answer in the reply, change no file for it, resolved true.
Cannot do it: reply why, resolved false.`,
}, reviewRoundExample)

var AdeReviewRoundMessage = define(Entry{
	ID: "ade.review.round.message", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:          "llmPrompts.entry.adeReviewRoundMessage.title",
	PurposeKey:        "llmPrompts.entry.adeReviewRoundMessage.description",
	UsedByKey:         "llmPrompts.entry.adeReviewRoundMessage.usedBy.body",
	RequiredFragments: []ID{"ade.review.comments"},
	Default: `Review of task {{.Title}}{{if .JiraKey}}
{{template "ade.jiraLine" .}}{{end}}
Repo {{.Repo}}, branch {{.Branch}} (base {{.Base}}), worktree {{.Worktree}}.{{if .ChangeRequestURL}}
PR {{.ChangeRequestURL}}{{end}}
Read the branch diff against the base first. The reviewer left these comments:
{{template "ade.review.comments" .}}`,
}, reviewRoundExample)

var AdeReviewFollowupMessage = define(Entry{
	ID: "ade.review.followup.message", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:          "llmPrompts.entry.adeReviewFollowupMessage.title",
	PurposeKey:        "llmPrompts.entry.adeReviewFollowupMessage.description",
	UsedByKey:         "llmPrompts.entry.adeReviewFollowupMessage.usedBy.body",
	RequiredFragments: []ID{"ade.review.comments"},
	Default: `Review round {{.Round}} on {{.Branch}}. The reviewer left these comments on your work:
{{template "ade.review.comments" .}}`,
}, reviewRoundExample)

var AdeReviewForwardMessage = define(Entry{
	ID: "ade.review.forward.message", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeReviewForwardMessage.title",
	PurposeKey: "llmPrompts.entry.adeReviewForwardMessage.description",
	UsedByKey:  "llmPrompts.entry.adeReviewForwardMessage.usedBy.body",
	Default: `My review comments on {{.Repo}} {{.Branch}} (base {{.Base}}):
{{range .Comments}}id {{.ID}} {{.Kind}} {{.Path}}:{{.Lines}}{{if .Uncommitted}} (uncommitted){{end}}{{if .Stale}} (code moved or removed; locate by the text){{end}}
{{.Body}}
{{end}}Answer each question. Make the change a change comment asks for.`,
}, reviewRoundExample)

var AdePanelForwardMessage = define(Entry{
	ID: "ade.panel.forward.message", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adePanelForwardMessage.title",
	PurposeKey: "llmPrompts.entry.adePanelForwardMessage.description",
	UsedByKey:  "llmPrompts.entry.adePanelForwardMessage.usedBy.body",
	Default: `The user changed the task panel. Only the changes follow, as a diff; nothing else changed.
{{range .Items}}--- {{.Label}}
{{.Diff}}
{{end}}Take these changes into account in your current work.`,
}, PanelForwardVars{Items: []PanelForwardItemVar{
	{Label: "note (Implement, 14:05)", Diff: "@@ -2,3 +2,3 @@\n Use the new endpoint.\n-Keep the old flag.\n+Drop the old flag.\n Add a test."},
	{Label: "task title", Diff: "- Add login\n+ Add login form"},
}})

var AdeStartMessage = define(Entry{
	ID: "ade.start.message", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeStartMessage.title",
	PurposeKey: "llmPrompts.entry.adeStartMessage.description",
	UsedByKey:  "llmPrompts.entry.adeStartMessage.usedBy.body",
	Default: `Task: {{.Title}}{{if .JiraKey}}
{{template "ade.jiraLine" .}}{{end}}
{{template "ade.repoLine" .}}{{if .StepName}}
Step: {{.StepName}}{{end}}{{range .Context}}
{{.}}{{end}}{{if .Handover}}
{{template "ade.handoverBlock" .}}{{end}}
{{template "headless.space.suffix"}}{{if .Files.Folder}}
{{template "headless.space.files" .Files}}{{end}}{{if not .Files.Draft}}
{{template "ade.handoverLine"}}{{end}}`,
}, StartVars{
	Title: "Add login form", JiraKey: "KIRA-42", JiraURL: "https://jira.example.com/browse/KIRA-42",
	Repo: "kira-space", Branch: "feat/login", Worktree: "/work/kira-space/feat-login", StepName: "Implement",
	Context: []string{}, Handover: "Form wired; validation still missing.", HandoverFrom: "Design",
})

var AdeHandoverBlock = define(Entry{
	ID: "ade.handoverBlock", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeHandoverBlock.title",
	PurposeKey: "llmPrompts.entry.adeHandoverBlock.description",
	UsedByKey:  "llmPrompts.entry.adeHandoverBlock.usedBy.body",
	Default: `Handover from {{.HandoverFrom}}:
{{.Handover}}`,
}, HandoverBlockVars{HandoverFrom: "Design", Handover: "Form wired; validation still missing."})

// MailMessage is one queued message of a mailbox delivery.
type MailMessage struct {
	From string `json:"from"`
	Text string `json:"text"`
}

// MailboxVars fills ade.mailbox.delivery: the queued messages for one session, oldest first.
type MailboxVars struct {
	Messages []MailMessage `json:"messages"`
}

var AdeMailboxDelivery = define(Entry{
	ID: "ade.mailbox.delivery", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeMailboxDelivery.title",
	PurposeKey: "llmPrompts.entry.adeMailboxDelivery.description",
	UsedByKey:  "llmPrompts.entry.adeMailboxDelivery.usedBy.body",
	Default: `{{range $i, $m := .Messages}}{{if $i}}

{{end}}Message from {{$m.From}}: {{$m.Text}}{{end}}

Answer with state message.send if needed.`,
}, MailboxVars{Messages: []MailMessage{{From: "orchestrator", Text: "Build is next."}, {From: "Review", Text: "Tests pass."}}})

var AdePassHandover = define(Entry{
	ID: "ade.pass.handover", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adePassHandover.title",
	PurposeKey: "llmPrompts.entry.adePassHandover.description",
	UsedByKey:  "llmPrompts.entry.adePassHandover.usedBy.body",
	Default: `{{if .Message}}New pass. Message from the user:
{{.Message}}{{end}}{{if and .Message .Previous}}

{{end}}{{if .Previous}}Previous pass{{if .PreviousFrom}}, ended at {{.PreviousFrom}}{{end}}:
{{.Previous}}{{end}}`,
}, PassHandoverVars{Message: "Start with the API tasks.", Previous: "Spawned 3 tasks; 2 finished.", PreviousFrom: "Review"})

var AdeHandoverLine = define(Entry{
	ID: "ade.handoverLine", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:          "llmPrompts.entry.adeHandoverLine.title",
	PurposeKey:        "llmPrompts.entry.adeHandoverLine.description",
	UsedByKey:         "llmPrompts.entry.adeHandoverLine.usedBy.body",
	RequiredFragments: []ID{"space.rule.finish"},
	Default:           `When this stage is done, write your handover to its draft file in the task folder. {{template "space.rule.finish"}}`,
}, NoVars{})

var AdeRepoLine = define(Entry{
	ID: "ade.repoLine", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeRepoLine.title",
	PurposeKey: "llmPrompts.entry.adeRepoLine.description",
	UsedByKey:  "llmPrompts.entry.adeRepoLine.usedBy.body",
	Default:    `{{if .ReadOnlyRoot}}- Repo: {{.Repo}} (read only, in {{.ReadOnlyRoot}}){{else}}- Repo: {{.Repo}} · Branch: {{.Branch}} · Worktree: {{.Worktree}}{{end}}`,
}, RepoLineVars{Repo: "kira-space", Branch: "feat/login", Worktree: "/work/kira-space/feat-login"})

var AdeJiraLine = define(Entry{
	ID: "ade.jiraLine", Kind: KindFragment, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeJiraLine.title",
	PurposeKey: "llmPrompts.entry.adeJiraLine.description",
	UsedByKey:  "llmPrompts.entry.adeJiraLine.usedBy.body",
	Default:    `- Jira: {{.JiraKey}} {{.JiraURL}}`,
}, JiraLineVars{JiraKey: "KIRA-42", JiraURL: "https://jira.example.com/browse/KIRA-42"})

var AdeRebaseContextLine = define(Entry{
	ID: "ade.rebase.contextLine", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeRebaseContextLine.title",
	PurposeKey: "llmPrompts.entry.adeRebaseContextLine.description",
	UsedByKey:  "llmPrompts.entry.adeRebaseContextLine.usedBy.body",
	Default:    `- Last rebase of {{.Branch}} {{.Outcome}}: {{.Reason}} (run {{.RunID}}; see runs in state.yaml)`,
}, RebaseContextVars{Branch: "feat/login", Outcome: "failed", Reason: "conflicts in a.go", RunID: "run-7"})

var AdeKiraRequest = define(Entry{
	ID: "ade.kira.request", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeKiraRequest.title",
	PurposeKey: "llmPrompts.entry.adeKiraRequest.description",
	UsedByKey:  "llmPrompts.entry.adeKiraRequest.usedBy.body",
	Default: `Kira asks you to {{.Request}} {{.Branch}}.

{{.Body}}
{{- if .Operation}}

A {{.Operation}} is in progress in the worktree.{{end}}
{{- if .Conflicts}}

Conflicted files:
{{.Conflicts}}{{end}}
{{- if .Tried}}

Earlier requests for this branch:
{{.Tried}}{{end}}

Do the work with your own tools, then answer with state message.send to kira.`,
}, KiraRequestVars{Request: "rebase", Branch: "feat/login", Body: "Rebase onto origin/main.", Conflicts: "- a.go", Operation: "rebase", Tried: "- rebase"})

var AdeSendBackLine = define(Entry{
	ID: "ade.sendBack.line", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeSendBackLine.title",
	PurposeKey: "llmPrompts.entry.adeSendBackLine.description",
	UsedByKey:  "llmPrompts.entry.adeSendBackLine.usedBy.body",
	Default:    `{{.From}} failed on {{.Branch}}: {{.Reason}}. Fix the implementation.`,
}, SendBackVars{From: "Verify", Branch: "feat/login", Reason: "tests red"})

var RunResumeLine = define(Entry{
	ID: "run.resume.line", Kind: KindMessage, Apps: bothApps, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.runResumeLine.title",
	PurposeKey: "llmPrompts.entry.runResumeLine.description",
	UsedByKey:  "llmPrompts.entry.runResumeLine.usedBy.body",
	Default:    `Kira {{.App}} closed while you worked; your last turn was cut off. A tool call marked interrupted has an unknown outcome: it may have run in part. Check that action's current state (files, git, running processes) before you redo or skip it. Then continue the task.`,
}, ResumeVars{App: "Space"})

var RestoreContinueLine = define(Entry{
	ID: "restore.continue.line", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.restoreContinueLine.title",
	PurposeKey: "llmPrompts.entry.restoreContinueLine.description",
	UsedByKey:  "llmPrompts.entry.restoreContinueLine.usedBy.body",
	Default:    `Kira restarted: continue where you left off.`,
}, NoVars{})

// AdeStopGate answers a step session's stop while its step is open.
var AdeStopGate = define(Entry{
	ID: "ade.stop.gate", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:          "llmPrompts.entry.adeStopGate.title",
	PurposeKey:        "llmPrompts.entry.adeStopGate.description",
	UsedByKey:         "llmPrompts.entry.adeStopGate.usedBy.body",
	RequiredFragments: []ID{"space.rule.finish"},
	Default: `Kira: step {{.Step}} is still open.{{if .Goal}}
Goal: {{.Goal}}{{end}}{{if .Phase}}
Playbook phase: {{.Phase}}{{end}}{{range .DoneWhen}}
Done when: {{.}}{{end}}{{if .Steps}}
{{.Steps}}{{end}}
Draft: {{.Draft}}
{{template "space.rule.finish"}} Stopping again ends this turn.`,
}, StopGateVars{
	Step: "Implement", Goal: "Login form works", Phase: "Wire the form to the API.", DoneWhen: []string{"the form submits"},
	Steps: "[>] 2 Implement  (1/3)\n    [ ] 2 Validate\n    [ ] 3 Style", Draft: "handovers/draft-implement.md",
})

// AdeStepFinished tells the orchestrator a step session finished and how to decide.
var AdeStepFinished = define(Entry{
	ID: "ade.step.finished", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeStepFinished.title",
	PurposeKey: "llmPrompts.entry.adeStepFinished.description",
	UsedByKey:  "llmPrompts.entry.adeStepFinished.usedBy.body",
	Default: `Step {{.Step}} finished: {{.Outcome}}{{if .Reason}} ({{.Reason}}){{end}}.{{if .Handover}}
Handover:
{{.Handover}}{{end}}
Decide with state step.decide {name: "{{.Step}}", decision: accept, sendBack, skip or divergence, reason}. divergence accepts a step that left the playbook.`,
}, StepFinishedVars{Step: "Implement", Outcome: "done", Reason: "form wired", Handover: "Form wired; validation missing."})

// SpaceCompactReminder answers a compacted session's start with the live steps; it lands at the
// tail of the compacted context, never in the cached prefix.
// AdeStepSentBack tells a step session its finished step went back to it.
var AdeStepSentBack = define(Entry{
	ID: "ade.step.sentBack", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.adeStepSentBack.title",
	PurposeKey: "llmPrompts.entry.adeStepSentBack.description",
	UsedByKey:  "llmPrompts.entry.adeStepSentBack.usedBy.body",
	Default:    `Step {{.Step}} is back with you: {{.Reason}}. Fix it, then call state step.finish again.`,
}, StepSentBackVars{Step: "Implement", Reason: "tests red"})

var SpaceCompactReminder = define(Entry{
	ID: "space.compact.reminder", Kind: KindMessage, Apps: spaceApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.spaceCompactReminder.title",
	PurposeKey: "llmPrompts.entry.spaceCompactReminder.description",
	UsedByKey:  "llmPrompts.entry.spaceCompactReminder.usedBy.body",
	RequiredFragments: []ID{
		"space.rule.folder", "space.rule.gitLocal", "space.rule.gitBookkeeping", "space.rule.gitNetwork",
		"space.rule.rebaseBase", "space.rule.links", "space.rule.finish",
	},
	Default: `Kira reminder (after compaction):
{{template "space.rule.folder" .}}
{{template "space.rule.gitLocal"}}
{{template "space.rule.gitBookkeeping"}}
{{template "space.rule.gitNetwork"}}
{{template "space.rule.rebaseBase"}}
{{template "space.rule.links"}}
{{template "space.rule.finish"}}{{if .Steps}}
Steps (current list in state.yaml):
{{.Steps}}{{end}}`,
}, ReminderVars{Folder: "/home/me/.kira-space/tasks/t1", Steps: "[x] 1 Plan\n[>] 2 Build"})

var DbmcpInstructions = define(Entry{
	ID: "dbmcp.instructions", Kind: KindInstructions, Apps: studioApp, Applies: NextCall,
	TitleKey:   "llmPrompts.entry.dbmcpInstructions.title",
	PurposeKey: "llmPrompts.entry.dbmcpInstructions.description",
	UsedByKey:  "llmPrompts.entry.dbmcpInstructions.usedBy.body",
	Default:    "Kira Studio. Start with `list`. A call may wait up to 10 minutes for approval. The user may hold a result for review; a withheld result is an error that says what already ran: never repeat that call. Temporary variables carry values between calls without passing through you: a later call uses {{plain.name}} or {{secret.name}} in `exec`, or `params` in `run_query`. `run_query` and `exec` take the same jq `select` and `keep`; SQL cells are text, use `tonumber`.",
}, NoVars{})

var DbmcpToolList = define(Entry{
	ID: "dbmcp.tool.list", Kind: KindTool, Apps: studioApp, Applies: NextCall, Name: "list",
	Default: "Lists what the user exposed and what each allows: connections (databases), environments (HTTP variables), scripts, temp variables.",
}, NoVars{})

var _ = arg(DbmcpToolList.id, "what", studioApp, NextCall, `Sections to return. Omit for all.`, NoVars{})

var DbmcpToolDescribe = define(Entry{
	ID: "dbmcp.tool.describe", Kind: KindTool, Apps: studioApp, Applies: NextCall, Name: "describe",
	Default: "Structure of a connection. No path: top level. A container path: its children, or with columns every table's columns in one call. A table path: columns, keys, indexes, row estimate.",
}, NoVars{})

var (
	_ = arg(DbmcpToolDescribe.id, "connectionId", studioApp, NextCall, `From list.`, NoVars{})
	_ = arg(DbmcpToolDescribe.id, "path", studioApp, NextCall, `A path from an earlier describe. Omit for the top level.`, NoVars{})
	_ = arg(DbmcpToolDescribe.id, "columns", studioApp, NextCall, `On a database or schema path: every table's columns instead of its children.`, NoVars{})
	_ = arg(DbmcpToolDescribe.id, "refresh", studioApp, NextCall, `Re-read instead of the cache.`, NoVars{})
)

var DbmcpToolBrowseTable = define(Entry{
	ID: "dbmcp.tool.browse_table", Kind: KindTool, Apps: studioApp, Applies: NextCall, Name: "browse_table",
	Default: "Read one table or view without SQL: rows, a row count, or pages. Use it for every plain read.",
}, NoVars{})

var (
	_ = arg(DbmcpToolBrowseTable.id, "connectionId", studioApp, NextCall, `From list.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "path", studioApp, NextCall, `Table path from describe.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "columns", studioApp, NextCall, `Omit for all.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "filters", studioApp, NextCall, `All must hold. At most 20.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "filters.column", studioApp, NextCall, `Column name.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "filters.op", studioApp, NextCall, `like: % and _ are wildcards. in: values, up to 50.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "filters.value", studioApp, NextCall, `Not for in, isNull, notNull.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "filters.values", studioApp, NextCall, `For in.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "order", studioApp, NextCall, `At most 5. The key is appended so pages do not overlap.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "order.column", studioApp, NextCall, `Column name.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "order.direction", studioApp, NextCall, `asc or desc.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "limit", studioApp, NextCall, `Page size, 1-{{.Max}}, default {{.Default}}.`, LimitVars{Default: 50, Max: 100})
	_ = arg(DbmcpToolBrowseTable.id, "offset", studioApp, NextCall, `The previous nextOffset.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "count", studioApp, NextCall, `Count the matching rows instead of returning them.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "confirm", studioApp, NextCall, `Ask the user to approve anyway; say why.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "exemption", studioApp, NextCall, `Only after a limit refusal; the refusal says how.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "exemption.id", studioApp, NextCall, `From the refusal.`, NoVars{})
	_ = arg(DbmcpToolBrowseTable.id, "exemption.reason", studioApp, NextCall, `One sentence for the user.`, NoVars{})
)

var DbmcpToolRunQuery = define(Entry{
	ID: "dbmcp.tool.run_query", Kind: KindTool, Apps: studioApp, Applies: NextCall, Name: "run_query",
	Default: "One statement for joins, grouped aggregates or expressions; plain reads go to browse_table. Declare the least mode that fits; a stronger statement is refused with the mode to use. Rows stop at maxRows; truncated says so.",
}, NoVars{})

var (
	_ = arg(DbmcpToolRunQuery.id, "connectionId", studioApp, NextCall, `From list.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "sql", studioApp, NextCall, `One statement.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "path", studioApp, NextCall, `Database path from describe; "" where the engine has none.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "mode", studioApp, NextCall, `read: SELECT-like. write: data changes. ddl: schema changes.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "maxRows", studioApp, NextCall, `1-{{.Max}}, default {{.Default}}.`, LimitVars{Default: 100, Max: 2000})
	_ = arg(DbmcpToolRunQuery.id, "explain", studioApp, NextCall, `Plan only, mode read.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "includeRaw", studioApp, NextCall, `With explain: the raw plan text too.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "params", studioApp, NextCall, `Temporary variable names in placeholder order, never values. Syntax: the connection's paramSyntax in list.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "select", studioApp, NextCall, `jq filter on the result JSON {columns, rows, rowCount, truncated}, after masking. Cells are text or null; use tonumber. Returns at most 64 KiB.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "keep", studioApp, NextCall, `Names to jq filters on the same JSON. Each result is stored as a temporary plain variable for later params; you never see it. At most 8; only when the query succeeds.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "confirm", studioApp, NextCall, `Ask the user to approve anyway; say why.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "exemption", studioApp, NextCall, `Only after a limit refusal; the refusal says how.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "exemption.id", studioApp, NextCall, `From the refusal.`, NoVars{})
	_ = arg(DbmcpToolRunQuery.id, "exemption.reason", studioApp, NextCall, `One sentence for the user.`, NoVars{})
)

var DbmcpToolOperations = define(Entry{
	ID: "dbmcp.tool.operations", Kind: KindTool, Apps: studioApp, Applies: NextCall, Name: "operations",
	Default: "List running work, exec too. cancel stops one; a cancelled write rolls back.",
}, NoVars{})

var _ = arg(DbmcpToolOperations.id, "cancel", studioApp, NextCall, `Operation id. Omit to list.`, NoVars{})

var DbmcpToolRunScript = define(Entry{
	ID: "dbmcp.tool.run_script", Kind: KindTool, Apps: studioApp, Applies: NextCall, Name: "run_script",
	Default: "Start a user script from list with scriptId, or read a run with runId: state, exit code, output tail. A short script waits up to waitSeconds; a long one returns at once and keeps running.",
}, NoVars{})

var (
	_ = arg(DbmcpToolRunScript.id, "scriptId", studioApp, NextCall, `From list.`, NoVars{})
	_ = arg(DbmcpToolRunScript.id, "runId", studioApp, NextCall, `From an earlier run_script.`, NoVars{})
	_ = arg(DbmcpToolRunScript.id, "params", studioApp, NextCall, `By parameter name: a string, or a list for multiselect.`, NoVars{})
	_ = arg(DbmcpToolRunScript.id, "waitSeconds", studioApp, NextCall, `0-{{.Max}}, default {{.Default}}; 0 for a long script.`, LimitVars{Default: 25, Max: 50})
	_ = arg(DbmcpToolRunScript.id, "lines", studioApp, NextCall, `Output lines, 1-{{.Max}}, default {{.Default}}.`, LimitVars{Default: 50, Max: 500})
	_ = arg(DbmcpToolRunScript.id, "contains", studioApp, NextCall, `Keep lines containing this text.`, NoVars{})
	_ = arg(DbmcpToolRunScript.id, "from", studioApp, NextCall, `tail or head, default tail.`, NoVars{})
	_ = arg(DbmcpToolRunScript.id, "confirm", studioApp, NextCall, `Ask the user to approve anyway; say why.`, NoVars{})
)

var DbmcpToolExec = define(Entry{
	ID: "dbmcp.tool.exec", Kind: KindTool, Apps: studioApp, Applies: NextCall, Name: "exec",
	Default: "Run one CLI command written in the grammar of its command argument, like a query: listed verbs and flags only. A read may run without asking.",
}, NoVars{})

var (
	_ = arg(DbmcpToolExec.id, "command", studioApp, NextCall, `One command in the grammar below: each flag its own word (-n NS or --namespace=NS, never -lA or -n3), values with spaces quoted. No pipes (filter output with select), &&, variables or substitution; > FILE or >> FILE writes stdout to a file. Every path must be in the worktree. Time caps: {{.Caps}}. {{.Grammar}}`, ExecVars{Grammar: "tool [-x]", Caps: "tool 10m"})
	_ = arg(DbmcpToolExec.id, "intent", studioApp, NextCall, `One sentence for the user: why.`, NoVars{})
	_ = arg(DbmcpToolExec.id, "effect", studioApp, NextCall, `Your verb's grammar group; > or >> makes it write. Lower is refused.`, NoVars{})
	_ = arg(DbmcpToolExec.id, "environmentId", studioApp, NextCall, `curl only. Id from the list tool.`, NoVars{})
	_ = arg(DbmcpToolExec.id, "select", studioApp, NextCall, `jq filter on the response, after masking. JSON: gets the parsed value. Other text: one string. Over 2 MiB: last lines kept. Filter an array: .items | map(select(.status == "Failed")). Count by field: group_by(.kind) | map({kind: .[0].kind, n: length}). Last 20 lines: split("\n") | .[-20:] | join("\n").`, NoVars{})
	_ = arg(DbmcpToolExec.id, "keep", studioApp, NextCall, `Names to jq filters. Each result is stored as a secret for later {{secret.NAME}}; you never see it. At most 8; curl 2xx or exit 0 only.`, NoVars{})
	_ = arg(DbmcpToolExec.id, "inputs", studioApp, NextCall, `curl only. Names of values only the user has (token, password, code), at most 4. The user types them in the approval; write each as {{secret.name}}. Never ask for them in chat.`, NoVars{})
	_ = arg(DbmcpToolExec.id, "confirm", studioApp, NextCall, `Ask the user to approve anyway; say why.`, NoVars{})
	_ = arg(DbmcpToolExec.id, "review", studioApp, NextCall, `true: the user sees the output first. Not for git or outsideSubset.`, NoVars{})
	_ = arg(DbmcpToolExec.id, "outsideSubset", studioApp, NextCall, `Only when no grammar form can do the job (verb or flag missing). The user sees the raw command, no breakdown, and always approves. Say in intent why the grammar falls short.`, NoVars{})
)

var DbmcpToolPrepare = define(Entry{
	ID: "dbmcp.tool.prepare", Kind: KindTool, Apps: studioApp, Applies: NextCall, Name: "prepare",
	Default: "Hand the user SQL, a curl or a script to run themselves: it opens unrun in a new tab of its module. For when the user wants to run, edit or read it. Returns only prepared, never results.",
}, NoVars{})

var (
	_ = arg(DbmcpToolPrepare.id, "kind", studioApp, NextCall, `sql, curl or script.`, NoVars{})
	_ = arg(DbmcpToolPrepare.id, "text", studioApp, NextCall, `Verbatim, at most {{.Max}} KiB. curl: one curl command, no pipes or &&. script: shell text.`, LimitVars{Max: 256})
	_ = arg(DbmcpToolPrepare.id, "connectionId", studioApp, NextCall, `sql only. From list.`, NoVars{})
	_ = arg(DbmcpToolPrepare.id, "path", studioApp, NextCall, `sql only. Database path from describe; "" for the console default.`, NoVars{})
)
