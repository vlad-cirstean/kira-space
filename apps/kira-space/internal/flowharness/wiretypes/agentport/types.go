// Package agentport is the test copy of the wire types of internal/agentport.
package agentport

type PortFile struct {
	Role   string `json:"role"`
	Path   string `json:"path"`
	Exists bool   `json:"exists"`
}

type PortProvider struct {
	ID    string     `json:"id"`
	Label string     `json:"label"`
	Files []PortFile `json:"files"`
}

type BackupsArgs struct {
	Provider string `json:"provider"`
}

type Backup struct {
	Role       string `json:"role"`
	Target     string `json:"target"`
	File       string `json:"file"`
	Taken      string `json:"taken"`
	Size       int64  `json:"size"`
	Restorable bool   `json:"restorable"`
	Reason     string `json:"reason"`
}

type RestoreArgs struct {
	Provider string `json:"provider"`
	File     string `json:"file"`
}

type ExportFile struct {
	Role     string `json:"role"`
	Path     string `json:"path"`
	Exists   bool   `json:"exists"`
	Changed  bool   `json:"changed"`
	Before   string `json:"before"`
	After    string `json:"after"`
	Language string `json:"language"`
}

type ExportServer struct {
	Name      string `json:"name"`
	Action    string `json:"action"`
	Transport string `json:"transport"`
	Target    string `json:"target"`
}

type Skipped struct {
	What   string `json:"what"`
	Reason string `json:"reason"`
}

type ExportPreview struct {
	Token      string         `json:"token"`
	Provider   string         `json:"provider"`
	Files      []ExportFile   `json:"files"`
	Servers    []ExportServer `json:"servers"`
	EnvNames   []string       `json:"envNames"`
	Skipped    []Skipped      `json:"skipped"`
	Notes      []string       `json:"notes"`
	CLIMissing bool           `json:"cliMissing"`
}

type ExportPreviewArgs struct {
	Provider string `json:"provider"`
}

type ExportApplyArgs struct {
	Token   string   `json:"token"`
	Files   []string `json:"files"`
	Servers bool     `json:"servers"`
}

type Source struct {
	Role    string `json:"role"`
	Path    string `json:"path"`
	Exists  bool   `json:"exists"`
	Problem string `json:"problem"`
}

type ImportPreview struct {
	Token    string   `json:"token"`
	Provider string   `json:"provider"`
	Sources  []Source `json:"sources"`
	Items    []Item   `json:"items"`
	Notes    []string `json:"notes"`
}

type ImportPreviewArgs struct {
	Provider string `json:"provider"`
}

type ImportSelection struct {
	ID   string `json:"id"`
	Mode string `json:"mode"`
}

type ImportApplyArgs struct {
	Token string            `json:"token"`
	Items []ImportSelection `json:"items"`
}

type PortResult struct {
	Written []string       `json:"written"`
	Backups []string       `json:"backups"`
	Servers []ServerResult `json:"servers"`
	Secrets []string       `json:"secrets"`
	Notes   []string       `json:"notes"`
}

type ServerResult struct {
	Name    string `json:"name"`
	Outcome string `json:"outcome"`
	Detail  string `json:"detail"`
}

type CancelArgs struct {
	Token string `json:"token"`
}

type Item struct {
	ID      string       `json:"id"`
	Kind    string       `json:"kind"`
	Source  string       `json:"source"`
	State   string       `json:"state"`
	Reason  string       `json:"reason"`
	Modes   []string     `json:"modes"`
	Text    string       `json:"text"`
	Current string       `json:"current"`
	Secrets []SecretSlot `json:"secrets"`
}

type SecretSlot struct {
	Name  string `json:"name"`
	Field string `json:"field"`
	Reuse bool   `json:"reuse"`
}

const StateNew = "new"
const StateSame = "same"
const StateConflict = "conflict"
const StateSkipped = "skipped"
