// Package llmprompts is the test copy of the wire types of internal/llmprompts.
package llmprompts

import (
	"encoding/json"
)

type VarView struct {
	Name     string `json:"name"`
	Required bool   `json:"required"`
	Example  string `json:"example"`
}

type PromptView struct {
	ID             ID        `json:"id"`
	Kind           Kind      `json:"kind"`
	Parent         ID        `json:"parent"`
	Field          string    `json:"field"`
	Name           string    `json:"name"`
	TitleKey       string    `json:"titleKey"`
	PurposeKey     string    `json:"purposeKey"`
	UsedByKey      string    `json:"usedByKey"`
	Applies        Applies   `json:"applies"`
	Vars           []VarView `json:"vars"`
	Fragments      []ID      `json:"fragments"`
	Schema         string    `json:"schema"`
	DefaultText    string    `json:"defaultText"`
	Text           string    `json:"text"`
	Hash           string    `json:"hash"`
	Overridden     bool      `json:"overridden"`
	Invalid        string    `json:"invalid"`
	DefaultChanged bool      `json:"defaultChanged"`
	UpdatedAt      int64     `json:"updatedAt"`
}

type PromptList struct {
	Prompts    []PromptView `json:"prompts"`
	StoreError string       `json:"storeError"`
	Revision   uint64       `json:"revision"`
}

type SaveArgs struct {
	Changes []Change `json:"changes"`
}

type PreviewArgs struct {
	ID   ID              `json:"id"`
	Text *string         `json:"text,omitempty"`
	Vars json.RawMessage `json:"vars,omitempty"`
}

type PromptPreview struct {
	Errors []Problem `json:"errors"`
	Parts  []Part    `json:"parts"`
}

type ID string

type App string

type Kind string

type Applies string

type Part struct {
	Text  string `json:"text"`
	Var   string `json:"var"`
	Value string `json:"value"`
}

type Change struct {
	ID       ID     `json:"id"`
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

type Problem struct {
	ID      ID     `json:"id"`
	Message string `json:"message"`
	Line    int    `json:"line"`
	Col     int    `json:"col"`
}

const Studio App = "studio"
const Space App = "space"
const KindSystem Kind = "system"
const KindMessage Kind = "message"
const KindSuffix Kind = "suffix"
const KindInstructions Kind = "instructions"
const KindTool Kind = "tool"
const KindArgument Kind = "argument"
const KindToolResult Kind = "toolResult"
const KindFragment Kind = "fragment"
const NextCall Applies = "nextCall"
const NewSession Applies = "newSession"
const MailFromAgent = "agent"
const MailFromKira = "kira"
const MailFromUser = "user"
const Folder = "prompts"
const File = "llm-prompts.json"
const MaxTextBytes = 32768
