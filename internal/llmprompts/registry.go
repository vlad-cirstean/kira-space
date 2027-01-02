// Package llmprompts holds the agent texts of the block's MCP server: the `dbmcp.*` entries of
// block.json, which the Rust registry reads too. Callers read the effective text through a Source.
package llmprompts

import (
	_ "embed"
	"encoding/json"
	"fmt"
	"reflect"
)

//go:embed block.json
var blockFile []byte

type ID string

type Kind string

const KindArgument Kind = "argument"

// NoVars is the vars type of an entry without variables.
type NoVars struct{}

type LimitVars struct {
	Default int `json:"default"`
	Max     int `json:"max"`
}

type ExecVars struct {
	Grammar string `json:"grammar"`
	// Caps is the time cap of each CLI, from the registry.
	Caps string `json:"caps"`
}

// examples is the typed variables of every entry that has some, with the values block.json records.
// An entry without one takes NoVars.
var examples = map[ID]any{
	"dbmcp.tool.browse_table.arg.limit":     LimitVars{Default: 50, Max: 100},
	"dbmcp.tool.run_query.arg.maxRows":      LimitVars{Default: 100, Max: 2000},
	"dbmcp.tool.run_script.arg.waitSeconds": LimitVars{Default: 25, Max: 50},
	"dbmcp.tool.run_script.arg.lines":       LimitVars{Default: 50, Max: 500},
	"dbmcp.tool.exec.arg.command":           ExecVars{Grammar: "tool [-x]", Caps: "tool 10m"},
	"dbmcp.tool.prepare.arg.text":           LimitVars{Max: 256},
}

type entry struct {
	ID   ID   `json:"id"`
	Kind Kind `json:"kind"`
	// Parent and Field tie an argument entry to its tool and JSON property.
	Parent  ID     `json:"parent"`
	Field   string `json:"field"`
	Default string `json:"default"`

	varsType reflect.Type
	literal  bool
}

var registry, byID = load()

func load() ([]*entry, map[ID]*entry) {
	var entries []*entry
	if err := json.Unmarshal(blockFile, &entries); err != nil {
		panic(fmt.Sprintf("llmprompts: block.json: %v", err))
	}
	ids := make(map[ID]*entry, len(entries))
	for _, e := range entries {
		example, ok := examples[e.ID]
		if !ok {
			example = NoVars{}
		}
		e.varsType = reflect.TypeOf(example)
		ids[e.ID] = e
	}
	// After the map is filled: a default may include another entry.
	for _, e := range entries {
		e.literal = e.varsType == reflect.TypeFor[NoVars]() && len(directIncludes(ids, e.Default)) == 0
	}
	return entries, ids
}

func mustEntry(id ID) *entry {
	e, ok := byID[id]
	if !ok {
		panic("llmprompts: unknown prompt " + string(id))
	}
	return e
}

// Prompt is the typed handle of one entry; V is its variables type.
type Prompt[V any] struct{ id ID }

func (p Prompt[V]) ID() ID { return p.id }

// Text is the effective text for v: the valid override rendered, else the default.
func (p Prompt[V]) Text(src Source, v V) string { return Render(src, p.id, v) }

func handle[V any](id ID) Prompt[V] {
	if t := reflect.TypeFor[V](); mustEntry(id).varsType != t {
		panic(fmt.Sprintf("llmprompts: %s does not take %s", id, t))
	}
	return Prompt[V]{id: id}
}

var (
	DbmcpInstructions    = handle[NoVars]("dbmcp.instructions")
	DbmcpToolList        = handle[NoVars]("dbmcp.tool.list")
	DbmcpToolDescribe    = handle[NoVars]("dbmcp.tool.describe")
	DbmcpToolBrowseTable = handle[NoVars]("dbmcp.tool.browse_table")
	DbmcpToolRunQuery    = handle[NoVars]("dbmcp.tool.run_query")
	DbmcpToolOperations  = handle[NoVars]("dbmcp.tool.operations")
	DbmcpToolRunScript   = handle[NoVars]("dbmcp.tool.run_script")
	DbmcpToolExec        = handle[NoVars]("dbmcp.tool.exec")
	DbmcpToolPrepare     = handle[NoVars]("dbmcp.tool.prepare")
)

type Resolved struct {
	Text       string
	Overridden bool
}

type Source interface {
	Resolve(id ID) Resolved
	Revision() uint64
}

type defaultSource struct{}

func (defaultSource) Resolve(id ID) Resolved { return Resolved{Text: mustEntry(id).Default} }
func (defaultSource) Revision() uint64       { return 0 }

// Defaults is the registry-only Source: no overrides.
func Defaults() Source { return defaultSource{} }
