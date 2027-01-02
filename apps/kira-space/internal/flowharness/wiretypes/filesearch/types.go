// Package filesearch is the test copy of the wire types of apps/kira-space/internal/filesearch.
package filesearch

type FoundPath struct {
	Path string `json:"path"`
	Dir  bool   `json:"dir"`
}

type FoundPaths struct {
	Paths     []FoundPath `json:"paths"`
	Truncated bool        `json:"truncated"`
}

type Match struct {
	Line              int    `json:"line"`
	Column            int    `json:"column"`
	EndColumn         int    `json:"endColumn"`
	Preview           string `json:"preview"`
	PreviewMatchStart int    `json:"previewMatchStart"`
	PreviewMatchEnd   int    `json:"previewMatchEnd"`
	TruncatedStart    bool   `json:"truncatedStart"`
	TruncatedEnd      bool   `json:"truncatedEnd"`
}

type FileMatches struct {
	Path      string  `json:"path"`
	Matches   []Match `json:"matches"`
	Truncated bool    `json:"truncated"`
}

type Stats struct {
	FilesScanned int  `json:"filesScanned"`
	FilesMatched int  `json:"filesMatched"`
	FilesSkipped int  `json:"filesSkipped"`
	Matches      int  `json:"matches"`
	Truncated    bool `json:"truncated"`
}

const MaxFound = 200000
const BinarySniffBytes = 8192
const MaxFileBytes = 8388608
const MaxMatches = 10000
const MaxMatchesPerFile = 500
