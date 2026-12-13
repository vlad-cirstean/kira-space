package adeflow_test

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakehost"
)

// merged into main. Contract ade-merged: tests/ui/ade-v2-merged.spec.ts asserts the same merged
// state per case.

// anyRemoteForge claims any origin URL, so a real bare origin still fetches while the fake host
// answers lookups.
type anyRemoteForge struct{ *fakehost.Forge }

var mergedMask = flowharness.Mask("startedAt", "finishedAt", "sessionId", "tip", "createdAt", "addedAt", "lastCommitAt", "dirtyToken", "mergedAt")

type mergedFx struct {
	*baseFx
	forge *fakehost.Forge
	other *flowharness.Repo
}
