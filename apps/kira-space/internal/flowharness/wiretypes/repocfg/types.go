// Package repocfg is the test copy of the wire types of apps/kira-space/internal/repocfg.
package repocfg

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configfs"
)

type FormArgs struct {
	File  string          `json:"file"`
	Text  string          `json:"text"`
	Edits []configfs.Edit `json:"edits"`
}

type FileItem struct {
	File     string                `json:"file"`
	Path     string                `json:"path"`
	Problem  *configfs.ViewProblem `json:"problem"`
	LastGood bool                  `json:"lastGood"`
	Repo     string                `json:"repo"`
}

type ListView struct {
	Dir   string     `json:"dir"`
	Files []FileItem `json:"files"`
}

type FileArgs struct {
	Path string `json:"path"`
	File string `json:"file"`
}

type SaveArgs struct {
	Path     string `json:"path"`
	File     string `json:"file"`
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

type FileView struct {
	File     string                `json:"file"`
	FilePath string                `json:"filePath"`
	Path     string                `json:"path"`
	Text     string                `json:"text"`
	Hash     string                `json:"hash"`
	Exists   bool                  `json:"exists"`
	Problem  *configfs.ViewProblem `json:"problem"`
	LastGood bool                  `json:"lastGood"`
	Editable bool                  `json:"editable"`
}

const Folder = "repos"
const MaxNicknameRunes = 40
const MaxIntegration = 10
const MaxEnvironments = 10
const MaxServices = 10
const MaxEnvScriptBytes = 4096
const MaxPrepareBytes = 65536
const MaxOriginBytes = 2048
