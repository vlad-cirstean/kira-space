// Package proof is the test copy of the wire types of apps/kira-space/internal/proof.
package proof

import (
	"encoding/json"
)

type Changed struct {
	SessionID string `json:"sessionId"`
}

type StepMeta struct {
	Ordinal       int    `json:"ordinal"`
	ID            string `json:"id"`
	Description   string `json:"description"`
	Language      string `json:"language"`
	Source        string `json:"source"`
	View          string `json:"view"`
	Bytes         int    `json:"bytes"`
	Diff          string `json:"diff"`
	OriginOrdinal *int   `json:"originOrdinal"`
}

type Revision struct {
	Rev       int        `json:"rev"`
	Reason    string     `json:"reason"`
	CreatedAt int64      `json:"createdAt"`
	Steps     []StepMeta `json:"steps"`
}

type Detail struct {
	ID       string   `json:"id"`
	TaskID   string   `json:"taskId"`
	Slug     string   `json:"slug"`
	Name     string   `json:"name"`
	Summary  string   `json:"summary"`
	ClosedAt int64    `json:"closedAt"`
	Current  Revision `json:"current"`
	Version  string   `json:"version"`
}

type StepDetail struct {
	StepMeta
	Query string          `json:"query"`
	Data  json.RawMessage `json:"data"`
}

type ViewStateEntry struct {
	Ordinal int       `json:"ordinal"`
	State   ViewState `json:"state"`
}

type Selection struct {
	Kind      string `json:"kind"`
	Row       *int   `json:"row,omitempty"`
	Col       *int   `json:"col,omitempty"`
	AnchorRow *int   `json:"anchorRow,omitempty"`
	AnchorCol *int   `json:"anchorCol,omitempty"`
	Rows      []int  `json:"rows,omitempty"`
	Cols      []int  `json:"cols,omitempty"`
}

type ViewState struct {
	QueryScrollTop   float64            `json:"queryScrollTop"`
	ResultScrollTop  float64            `json:"resultScrollTop"`
	ResultScrollLeft float64            `json:"resultScrollLeft"`
	Selection        *Selection         `json:"selection"`
	SelectedRow      *int               `json:"selectedRow"`
	Expanded         []string           `json:"expanded"`
	ColumnWidths     map[string]float64 `json:"columnWidths"`
}

const MaxRasterBytes = 10485760
const MaxSVGBytes = 2097152
const FormatPNG = "png"
const FormatJPEG = "jpeg"
const FormatWebP = "webp"
const FormatSVG = "svg"
const WindowKeyPrefix = "proof-"
const WindowWidth = 1152
const WindowHeight = 720
const ChannelChanged = "kira:proof:changed"
const ViewTable = "table"
const ViewDocument = "document"
const ViewKeyValue = "keyvalue"
const ViewMarkdown = "markdown"
const ViewImage = "image"
const MaxDescRunes = 200
const MaxSourceRunes = 64
const MaxQueryBytes = 65536
const MaxNameRunes = 80
const MaxSummaryRunes = 500
