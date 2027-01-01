package block

import (
	"sync/atomic"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// textSource is the user's prompt texts as the core last sent them.
type textSource struct{ texts atomic.Pointer[door.Texts] }

func (s *textSource) Resolve(id llmprompts.ID) llmprompts.Resolved {
	if t := s.texts.Load(); t != nil {
		if text, ok := t.Overrides[string(id)]; ok {
			return llmprompts.Resolved{Text: text, Overridden: true}
		}
	}
	return llmprompts.Defaults().Resolve(id)
}

func (s *textSource) Revision() uint64 {
	if t := s.texts.Load(); t != nil {
		return t.Revision
	}
	return 0
}
