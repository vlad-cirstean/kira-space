// Package configsync is the test copy of the wire types of apps/kira-space/internal/configsync.
package configsync

type Preview struct {
	Token  string     `json:"token"`
	Commit string     `json:"commit"`
	Rows   []Row      `json:"rows"`
	Files  []FileDiff `json:"files"`
}

type ApplyResult struct {
	Applied int    `json:"applied"`
	Kept    int    `json:"kept"`
	Blocked int    `json:"blocked"`
	Backup  string `json:"backup"`
}

type Problem struct {
	Kind    string `json:"kind"`
	Message string `json:"message"`
}

type Row struct {
	ID           string   `json:"id"`
	Module       string   `json:"module"`
	File         string   `json:"file"`
	Entry        string   `json:"entry"`
	Kind         string   `json:"kind"`
	Deactivated  bool     `json:"deactivated"`
	RunsCommands bool     `json:"runsCommands"`
	Problem      string   `json:"problem"`
	UnsetSecrets []string `json:"unsetSecrets"`
	Target       string   `json:"target,omitempty"`
	Repo         string   `json:"repo,omitempty"`
	Origin       string   `json:"origin,omitempty"`
}

type FileDiff struct {
	Module        string `json:"module"`
	File          string `json:"file"`
	Current       string `json:"current"`
	After         string `json:"after"`
	CurrentExists bool   `json:"currentExists"`
	AfterExists   bool   `json:"afterExists"`
}

type ModuleInfo struct {
	Name        string   `json:"name"`
	Mode        string   `json:"mode"`
	Modes       []string `json:"modes"`
	Units       int      `json:"units"`
	Deactivated int      `json:"deactivated"`
}

type Status struct {
	Configured   bool         `json:"configured"`
	URL          string       `json:"url"`
	Branch       string       `json:"branch"`
	FetchMinutes int          `json:"fetchMinutes"`
	Fetched      string       `json:"fetched"`
	Applied      string       `json:"applied"`
	FetchedAt    string       `json:"fetchedAt"`
	AppliedAt    string       `json:"appliedAt"`
	Fetching     bool         `json:"fetching"`
	Problem      *Problem     `json:"problem"`
	Changes      int          `json:"changes"`
	Available    bool         `json:"available"`
	ShowToast    bool         `json:"showToast"`
	Modules      []ModuleInfo `json:"modules"`
}

const DirName = ".sync"
const ProblemAuth = "auth"
const ProblemNetwork = "network"
const ProblemNotFound = "notFound"
const ProblemBranch = "branch"
const ProblemGit = "git"
const ProblemManifest = "manifest"
const ProblemSettings = "settings"
const ProblemInterrupted = "interrupted"
const ModeLocal = "local"
const ModeShared = "shared"
const ModeCombined = "combined"
const KindAdd = "add"
const KindModify = "modify"
const KindDelete = "delete"
const KindConflict = "conflict"
const KindBlocked = "blocked"
const KindUnchanged = "unchanged"
const KindUnmatched = "unmatched"
const ChoiceMine = "mine"
const ChoiceShared = "shared"
