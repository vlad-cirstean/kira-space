package bridge

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"

// ChannelRepoConfigChanged is pushed, payload-free, when a repo file changes or saves, or the
// file-error set changes.
const ChannelRepoConfigChanged = "kira:repoConfig:changed"

// RepoConfigService is the binding-name shim over repocfg.Service.
type RepoConfigService struct {
	*repocfg.Service
}

// RepoConfigChanged is the store's reload target.
func RepoConfigChanged(ev *Events) { ev.Broadcast(ChannelRepoConfigChanged) }
