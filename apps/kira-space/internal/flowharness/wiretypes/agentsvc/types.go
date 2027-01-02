// Package agentsvc is the test copy of the wire types of internal/harness/agentsvc.
package agentsvc

type ModelOption struct {
	ID    string `json:"id"`
	Label string `json:"label"`
}

type Info struct {
	ID            string        `json:"id"`
	Label         string        `json:"label"`
	ProductLabel  string        `json:"productLabel"`
	Command       string        `json:"command"`
	HeadlessLabel string        `json:"headlessLabel"`
	Models        []ModelOption `json:"models"`
	DefaultModel  string        `json:"defaultModel"`
	Hooks         bool          `json:"hooks"`
	Usage         bool          `json:"usage"`
}

type Entry struct {
	Info
	Available bool `json:"available"`
}
