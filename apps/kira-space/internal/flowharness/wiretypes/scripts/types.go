// Package scripts is the test copy of the wire types of internal/scripts.
package scripts

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configfs"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/secrets"
)

type FormArgs struct {
	File  string          `json:"file"`
	Text  string          `json:"text"`
	Edits []configfs.Edit `json:"edits"`
}

type MoveArgs struct {
	ID         string  `json:"id"`
	Collection string  `json:"collection"`
	BeforeID   *string `json:"beforeId"`
}

type RenameCollectionArgs struct {
	Name    string `json:"name"`
	NewName string `json:"newName"`
}

type DeleteCollectionArgs struct {
	Name string `json:"name"`
}

type FileView struct {
	configfs.FileView
	ID string `json:"id"`
}

type MCPAccess struct {
	Enabled     bool   `json:"enabled"`
	Description string `json:"description"`
	Run         string `json:"run"`
	Mode        string `json:"mode"`
	Timeout     string `json:"timeout"`
}

type Schedule struct {
	Cron     string              `json:"cron"`
	Timezone string              `json:"timezone"`
	Enabled  bool                `json:"enabled"`
	Confirm  bool                `json:"confirm"`
	Timeout  string              `json:"timeout"`
	Params   map[string][]string `json:"params"`
	TaskID   string              `json:"taskId"`
	BranchID string              `json:"branchId"`
}

type CustomScript struct {
	ID           string     `json:"id"`
	Name         string     `json:"name"`
	Command      string     `json:"command"`
	WorkingDir   string     `json:"workingDir"`
	DirMode      string     `json:"dirMode"`
	Color        string     `json:"color"`
	Collection   string     `json:"collection"`
	SortOrder    int        `json:"sortOrder"`
	CreatedAt    string     `json:"createdAt"`
	UpdatedAt    string     `json:"updatedAt"`
	Kind         string     `json:"kind"`
	Params       []Param    `json:"params"`
	Smart        *Smart     `json:"smart"`
	UseAdeDir    bool       `json:"useAdeDir"`
	Schedule     *Schedule  `json:"schedule"`
	Environment  string     `json:"environment"`
	MCP          *MCPAccess `json:"mcp"`
	SavedSecrets []string   `json:"savedSecrets"`
}

type Collection struct {
	Name      string `json:"name"`
	SortOrder int    `json:"sortOrder"`
}

type Snapshot struct {
	Dir           string         `json:"dir"`
	Collections   []Collection   `json:"collections"`
	Scripts       []CustomScript `json:"scripts"`
	Problems      []FileProblem  `json:"problems"`
	SecretStorage secrets.Status `json:"secretStorage"`
}

type FileProblem struct {
	File     string `json:"file"`
	ID       string `json:"id"`
	Line     int    `json:"line"`
	Message  string `json:"message"`
	LastGood bool   `json:"lastGood"`
}

type CustomScriptFields struct {
	Name        string     `json:"name"`
	Command     string     `json:"command"`
	WorkingDir  string     `json:"workingDir"`
	DirMode     string     `json:"dirMode"`
	Color       string     `json:"color"`
	Collection  string     `json:"collection"`
	Kind        string     `json:"kind"`
	Params      []Param    `json:"params"`
	Smart       *Smart     `json:"smart"`
	UseAdeDir   bool       `json:"useAdeDir"`
	Environment string     `json:"environment,omitempty"`
	Schedule    *Schedule  `json:"schedule"`
	MCP         *MCPAccess `json:"mcp"`
}

type CreateArgs struct {
	Fields       CustomScriptFields `json:"fields"`
	SecretValues map[string]*string `json:"secretValues"`
}

type DeleteArgs struct {
	ID string `json:"id"`
}

type FileArgs struct {
	File string `json:"file"`
}

type SaveFileArgs struct {
	File     string `json:"file"`
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

type SetSecretsArgs struct {
	ID     string             `json:"id"`
	Values map[string]*string `json:"values"`
}

type SetScheduleTargetArgs struct {
	ID       string `json:"id"`
	TaskID   string `json:"taskId"`
	BranchID string `json:"branchId"`
}

type ReorderArgs struct {
	Collection string   `json:"collection"`
	IDs        []string `json:"ids"`
}

type ReorderCollectionsArgs struct {
	Names []string `json:"names"`
}

type Param struct {
	Name     string   `json:"name"`
	Type     string   `json:"type"`
	Options  []string `json:"options"`
	Default  []string `json:"default"`
	Required bool     `json:"required"`
	Secret   bool     `json:"secret"`
}

type MCPChoice struct {
	Server   string   `json:"server"`
	AllTools bool     `json:"allTools"`
	Tools    []string `json:"tools"`
}

type Smart struct {
	Model        string      `json:"model"`
	MaxBudgetUSD float64     `json:"maxBudgetUsd"`
	NoCostCap    bool        `json:"noCostCap"`
	Timeout      string      `json:"timeout"`
	Tools        []string    `json:"tools"`
	BashPatterns []string    `json:"bashPatterns"`
	MCP          []MCPChoice `json:"mcp"`
}

type Part struct {
	Text  string `json:"text"`
	Var   string `json:"var"`
	Value string `json:"value"`
}

type Dir struct {
	Path    string `json:"path"`
	Mode    string `json:"mode"`
	Base    string `json:"base"`
	Blocker string `json:"blocker"`
	Branch  string `json:"branch"`
	Pending bool   `json:"pending"`
}

const EnvOff = "off"
const EnvActive = "active"
const FileExt = ".yaml"
const Folder = "runs"
const MCPRunPrompt = "prompt"
const MCPRunAllow = "allow"
const MCPModeShort = "short"
const MCPModeLong = "long"
const LongMCPTimeout = "24h"
const MaxMCPDescriptionRunes = 1000
const DefaultScheduleTimeout = "30m"
const MaxNextFires = 10
const DirModeKira = "kira"
const DirModeFixed = "fixed"
const DirModeWorktree = "worktree"
const MaxCollectionRunes = 64
const KindScript = "script"
const KindSmart = "smart"
const ParamText = "text"
const ParamSelect = "select"
const ParamMultiselect = "multiselect"
const DefaultBudgetUSD = 1
const DefaultTimeout = "15m"
const MaxPrompt = 20000
const MaxParams = 20
const MaxOptions = 50
const MaxOptionRunes = 200
const MaxTextValue = 2000
const MaxPatterns = 30
const MaxPatternRunes = 200
const MaxMCPServers = 10
const MaxMCPTools = 100
const MinBudgetUSD = 0.05
const MaxBudgetUSD = 25
const SecretMask = "••••"
