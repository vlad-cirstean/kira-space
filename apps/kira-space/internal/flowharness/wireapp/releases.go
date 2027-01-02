package wireapp

import (
	"bytes"
	"encoding/json"
	"fmt"
	"os/exec"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
)

// Release and ReleaseAsset are a release as the GitHub API lists it.
type Release struct {
	Tag        string         `json:"tag_name"`
	Draft      bool           `json:"draft"`
	Prerelease bool           `json:"prerelease"`
	Assets     []ReleaseAsset `json:"assets"`
}

type ReleaseAsset struct {
	ID     int    `json:"id"`
	Name   string `json:"name"`
	State  string `json:"state"`
	Size   int    `json:"size"`
	Digest string `json:"digest"`
}

// PublishedRelease is a release of tag with asset uploaded.
func PublishedRelease(asset, tag string) Release {
	return Release{Tag: tag, Assets: []ReleaseAsset{{
		ID: 1, Name: asset, State: "uploaded", Size: 10, Digest: "sha256:" + strings.Repeat("0", 64),
	}}}
}

// FormatIndex builds the index the updater reads with the tool of the release workflows.
func FormatIndex(t testing.TB, rels []Release, asset string) (string, error) {
	t.Helper()
	listing, err := json.Marshal(rels)
	if err != nil {
		return "", err
	}
	var out, errOut bytes.Buffer
	cmd := exec.Command(rig.ReleaseTool.Path(t), "index", "-asset", asset)
	cmd.Stdin, cmd.Stdout, cmd.Stderr = bytes.NewReader(listing), &out, &errOut
	if err := cmd.Run(); err != nil {
		return "", fmt.Errorf("%w: %s", err, errOut.String())
	}
	return out.String(), nil
}

// ReleaseIndex is an index listing tags as published releases of asset.
func ReleaseIndex(asset string, tags ...string) string {
	var b strings.Builder
	b.WriteString("# kira-release-index 1\n")
	for _, tag := range tags {
		fmt.Fprintf(&b, "%s %s 10 sha256:%s\n", tag, asset, strings.Repeat("0", 64))
	}
	return b.String()
}
