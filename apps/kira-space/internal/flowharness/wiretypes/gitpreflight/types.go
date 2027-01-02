// Package gitpreflight is the test copy of the wire types of apps/kira-space/internal/gitpreflight.
package gitpreflight

type CheckoutTarget struct {
	Kind string `json:"kind"`
	Name string `json:"name"`
}

type CreatesTracking struct {
	Branch   string `json:"branch"`
	Upstream string `json:"upstream"`
}

type CheckoutBlocker struct {
	Kind         string               `json:"kind"`
	Paths        []string             `json:"paths,omitempty"`
	Operation    *InProgressOperation `json:"operation,omitempty"`
	Branch       string               `json:"branch,omitempty"`
	WorktreePath string               `json:"worktreePath,omitempty"`
}

type CheckoutPreflight struct {
	Target          CheckoutTarget    `json:"target"`
	Detaches        bool              `json:"detaches"`
	CreatesTracking *CreatesTracking  `json:"createsTracking,omitempty"`
	Carried         []string          `json:"carried"`
	Blockers        []CheckoutBlocker `json:"blockers"`
	Verdict         string            `json:"verdict"`
	Routes          []string          `json:"routes"`
}

type InProgressKind string

type InProgressOperation struct {
	Kind            InProgressKind `json:"kind"`
	OtherSha        *string        `json:"otherSha,omitempty"`
	HeadName        *string        `json:"headName,omitempty"`
	ConflictedPaths []string       `json:"conflictedPaths"`
	CanContinue     bool           `json:"canContinue"`
	CanAbort        bool           `json:"canAbort"`
	IsSequence      bool           `json:"isSequence"`
	UnmergedCount   int            `json:"unmergedCount"`
	CanSkip         bool           `json:"canSkip"`
}

type PullStrategy string

type PullStrategySource string

type PullRoute string

type PullBlocker string

type PullPreflight struct {
	Strategy     PullStrategy       `json:"strategy"`
	Source       PullStrategySource `json:"source"`
	RebaseMerges bool               `json:"rebaseMerges"`
	Upstream     *string            `json:"upstream"`
	Ahead        int                `json:"ahead"`
	Behind       int                `json:"behind"`
	Dirty        bool               `json:"dirty"`
	Routes       []PullRoute        `json:"routes"`
	Blockers     []PullBlocker      `json:"blockers"`
}

type PushPreflight struct {
	Upstream         *string `json:"upstream"`
	WouldSetUpstream bool    `json:"wouldSetUpstream"`
	Ahead            int     `json:"ahead"`
	Behind           int     `json:"behind"`
	RemoteTip        *string `json:"remoteTip"`
	ProtectedBy      *string `json:"protectedBy"`
	FastForward      bool    `json:"fastForward"`
	ResolvedBranch   string  `json:"resolvedBranch"`
}

type StashBranchName struct {
	Valid  bool    `json:"valid"`
	Error  *string `json:"error,omitempty"`
	Exists bool    `json:"exists"`
}

type StashBranchPreflight struct {
	Name     StashBranchName   `json:"name"`
	Checkout CheckoutPreflight `json:"checkout"`
	Verdict  string            `json:"verdict"`
}

type HeadState struct {
	Kind string `json:"kind"`
	Name string `json:"name,omitempty"`
	SHA  string `json:"sha,omitempty"`
}

type StatusCounts struct {
	Staged    int `json:"staged"`
	Unstaged  int `json:"unstaged"`
	Untracked int `json:"untracked"`
	Unmerged  int `json:"unmerged"`
}

type StatusUpstream struct {
	Name   string `json:"name"`
	Ahead  int    `json:"ahead"`
	Behind int    `json:"behind"`
}

type AutoFetchStatus struct {
	State   string `json:"state"`
	Kind    string `json:"kind"`
	Message string `json:"message"`
	At      string `json:"at"`
}

type StatusSummary struct {
	Head           HeadState            `json:"head"`
	Upstream       *StatusUpstream      `json:"upstream,omitempty"`
	Counts         StatusCounts         `json:"counts"`
	IsClean        bool                 `json:"isClean"`
	DirtyPaths     []string             `json:"dirtyPaths"`
	DirtyTruncated bool                 `json:"dirtyTruncated"`
	InProgress     *InProgressOperation `json:"inProgress"`
	AutoFetch      *AutoFetchStatus     `json:"autoFetch"`
}

type WorktreeAddBlocker struct {
	Kind         string `json:"kind"`
	Path         string `json:"path,omitempty"`
	Branch       string `json:"branch,omitempty"`
	WorktreePath string `json:"worktreePath,omitempty"`
	StartPoint   string `json:"startPoint,omitempty"`
}

type WorktreeAddNote struct {
	Kind string `json:"kind"`
	Path string `json:"path,omitempty"`
}

type WorktreeAddPreflight struct {
	Path     string               `json:"path"`
	Mode     string               `json:"mode"`
	Branch   string               `json:"branch,omitempty"`
	Blockers []WorktreeAddBlocker `json:"blockers"`
	Notes    []WorktreeAddNote    `json:"notes"`
	Verdict  string               `json:"verdict"`
	Routes   []string             `json:"routes"`
}

type WorktreeRemoveBlocker struct {
	Kind   string `json:"kind"`
	Path   string `json:"path,omitempty"`
	Reason string `json:"reason,omitempty"`
}

type WorktreeRemovePreflight struct {
	Path                      string                  `json:"path"`
	Blockers                  []WorktreeRemoveBlocker `json:"blockers"`
	RequiresTypedConfirmation bool                    `json:"requiresTypedConfirmation"`
	ConfirmToken              string                  `json:"confirmToken,omitempty"`
	Routes                    []string                `json:"routes"`
	Verdict                   string                  `json:"verdict"`
}

const InProgressMerge InProgressKind = "merge"
const InProgressCherryPick InProgressKind = "cherryPick"
const InProgressRevert InProgressKind = "revert"
const InProgressRebase InProgressKind = "rebase"
const InProgressBisect InProgressKind = "bisect"
const InProgressUnmergedOnly InProgressKind = "unmergedOnly"
const PullFFOnly PullStrategy = "ff-only"
const PullMerge PullStrategy = "merge"
const PullRebase PullStrategy = "rebase"
const SourceExplicit PullStrategySource = "explicit"
const SourceSetting PullStrategySource = "setting"
const SourceBranchConfig PullStrategySource = "branchConfig"
const SourcePullConfig PullStrategySource = "pullConfig"
const SourceDefault PullStrategySource = "default"
const RouteStashAndCarry PullRoute = "stashAndCarry"
const BlockerDirtyNonFastForward PullBlocker = "dirtyNonFastForward"
const DirtyPathsDisplayCap = 200
