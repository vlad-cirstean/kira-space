// Package hosts is the test copy of the wire types of apps/kira-space/internal/hosts.
package hosts

type ImageSpec struct {
	Kind        string `json:"kind"`
	Base        string `json:"base,omitempty"`
	SetupScript string `json:"setupScript,omitempty"`
}

const KindDocker = "docker"
const ImageKiraDev = "kira-dev"
const ImageCustom = "custom"
const MaxNameLen = 64
const MaxScriptBytes = 65536
