// Package agentctx is the test copy of the wire types of internal/agentctx.
package agentctx

type SaveArgs struct {
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

type ViewProblem struct {
	Line    int    `json:"line"`
	Message string `json:"message"`
}

type View struct {
	Folder        string       `json:"folder"`
	File          string       `json:"file"`
	Path          string       `json:"path"`
	Exists        bool         `json:"exists"`
	Text          string       `json:"text"`
	Hash          string       `json:"hash"`
	Editable      bool         `json:"editable"`
	Problem       *ViewProblem `json:"problem"`
	LastGood      bool         `json:"lastGood"`
	MaxBytes      int          `json:"maxBytes"`
	KeepsOnResume []string     `json:"keepsOnResume"`
}

const File = "context.md"
const MaxBytes = 32768
const Folder = "agent"
