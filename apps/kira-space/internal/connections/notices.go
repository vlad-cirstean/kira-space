package connections

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// The upgrade notices: one popup per connection closed to agents. v0.5 minor bump: drop.

// SyncNotices opens and closes the notices for the current rows.
func (s *Service) SyncNotices() {
	list, err := s.deps.Conns.List()
	if err != nil {
		return
	}
	s.syncNotices(list)
}

func (s *Service) syncNotices(list []model.ConnectionSummary) {
	if s.deps.Prompts == nil {
		return
	}
	s.noticeMu.Lock()
	defer s.noticeMu.Unlock()
	held := map[string]bool{}
	for _, c := range list {
		var title string
		switch {
		case c.McpHeld:
			title = i18n.T("backend.prompt.mcpHeld.title", map[string]string{"name": c.Name})
		case c.McpQueriesHeld:
			title = i18n.T("backend.prompt.mcpQueriesHeld.title", map[string]string{"name": c.Name})
		default:
			continue
		}
		held[c.ID] = true
		s.deps.Prompts.Open(door.PromptOpen{Kind: noticeKind, Ref: c.ID, Title: title})
	}
	for id := range s.noticed {
		if !held[id] {
			s.deps.Prompts.Close(door.PromptRef{Kind: noticeKind, Ref: id})
		}
	}
	s.noticed = held
}

// noticeKind is the core's prompt kind of these notices.
const noticeKind = "mcp-held"

// DismissMcpNotice keeps the connection closed to agents and drops its notice.
func (s *Service) DismissMcpNotice(id string) error {
	if err := s.deps.Files.DismissHold(id); err != nil {
		return connfiles.IPCError(err)
	}
	s.emitListChanged()
	return nil
}
