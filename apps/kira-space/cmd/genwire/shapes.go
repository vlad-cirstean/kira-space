package main

import (
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentcfg"
)

const genwirePkg = repoModule + "apps/kira-space/cmd/genwire"

// shapes describe the JSON a type with its own MarshalJSON writes: every arm's field of a tagged
// union, absent on the other arms.
var shapes = map[string]any{
	spacePkg + "storage/model.SortSpec":       sortSpecShape{},
	spacePkg + "storage/model.PageCursor":     pageCursorShape{},
	spacePkg + "storage/model.MutationRowOp":  mutationRowOpShape{},
	repoModule + "internal/agentcfg.Settings": agentSettingsShape{},
}

// handWritten are the types kira-wire writes by hand, by their Go type.
var handWritten = map[string]string{
	spacePkg + "storage/model.RowValues":       "RowValues",
	spacePkg + "storage/model.ParamValues":     "StringList",
	repoModule + "internal/scripts.StringList": "StringList",
	spacePkg + "door.Empty":                    "Empty",
	spacePkg + "door.Secret":                   "Secret",
	// A marker the graph plane replaces with the FlatBuffers blob.
	spacePkg + "gitrpc.commitsBlob": "Json",
}

type sortSpecShape struct {
	Kind  string           `json:"kind"`
	Terms []model.SortTerm `json:"terms,omitempty"`
	Text  *string          `json:"text,omitempty"`
}

type pageCursorShape struct {
	Mode   string  `json:"mode"`
	Offset *int    `json:"offset,omitempty"`
	Token  *string `json:"token,omitempty"`
}

type mutationRowOpShape struct {
	Kind    string           `json:"kind"`
	Key     *model.RowValues `json:"key,omitempty"`
	Changes *model.RowValues `json:"changes,omitempty"`
	Values  *model.RowValues `json:"values,omitempty"`
	Expect  *model.RowValues `json:"expect,omitempty"`
}

// The keys of Sections sit beside the other fields.
type agentSettingsShape struct {
	Env         map[string]string             `json:"env,omitempty"`
	Permissions agentcfg.Permissions          `json:"permissions"`
	MCPServers  map[string]agentcfg.MCPServer `json:"mcp_servers,omitempty"`
	Hooks       map[string]agentcfg.HookDef   `json:"hooks,omitempty"`
	Sections    map[string]json.RawMessage    `json:",flatten"`
}
