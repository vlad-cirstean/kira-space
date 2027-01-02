// Package appsettings is the test copy of the wire types of internal/appsettings.
package appsettings

type Agent struct {
	Provider string `json:"provider"`
	Hermetic bool   `json:"hermetic"`
}

type AgentPatch struct {
	Provider *string `json:"provider,omitempty"`
	Hermetic *bool   `json:"hermetic,omitempty"`
}

type Appearance struct {
	FontFamily  string `json:"fontFamily"`
	FontSize    int    `json:"fontSize"`
	RowDensity  string `json:"rowDensity"`
	WordWrap    bool   `json:"wordWrap"`
	RowColoring bool   `json:"rowColoring"`
}

type AppearancePatch struct {
	FontFamily  *string `json:"fontFamily,omitempty"`
	FontSize    *int    `json:"fontSize,omitempty"`
	RowDensity  *string `json:"rowDensity,omitempty"`
	WordWrap    *bool   `json:"wordWrap,omitempty"`
	RowColoring *bool   `json:"rowColoring,omitempty"`
}
