// Package agentcfg is the test copy of the wire types of internal/agentcfg.
package agentcfg

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configfs"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/secrets"
)

type ServerList struct {
	Source  string               `json:"source"`
	Servers []harness.UserServer `json:"servers"`
}

type SaveArgs struct {
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

type SetSecretArgs struct {
	Name  string `json:"name"`
	Value string `json:"value"`
}

type DeleteSecretArgs struct {
	Name string `json:"name"`
}

type View struct {
	FileView
	Storage   secrets.Status `json:"storage"`
	Secrets   []SecretView   `json:"secrets"`
	Providers []ProviderView `json:"providers"`
}

type SecretView struct {
	Name       string `json:"name"`
	Set        bool   `json:"set"`
	Referenced bool   `json:"referenced"`
}

type ProviderView struct {
	ID    string     `json:"id"`
	Label string     `json:"label"`
	Files []FileText `json:"files"`
	Env   []EnvText  `json:"env"`
	Notes []string   `json:"notes"`
	Kira  []string   `json:"kira"`
}

type FileText struct {
	Name string `json:"name"`
	Text string `json:"text"`
}

type EnvText struct {
	Name  string `json:"name"`
	Value string `json:"value"`
}

type FileView struct {
	configfs.FileView
	Folder   string `json:"folder"`
	Exists   bool   `json:"exists"`
	MaxBytes int    `json:"maxBytes"`
}

const SecretOwner = "agent"
const SourceApp = "app"
const SourceAgent = "agent"
const File = "settings.yaml"
const MaxBytes = 262144
