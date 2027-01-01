package appwire

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/prompts"
)

type promptsDoor struct{ w *Wired }

func (d promptsDoor) Open(p door.PromptOpen) {
	kind := prompts.Kind(p.Kind)
	d.w.Prompts.Open(prompts.Prompt{ID: prompts.ID(kind, p.Ref), Kind: kind, Ref: p.Ref, Title: p.Title, CreatedAt: p.CreatedAt})
}

func (d promptsDoor) Close(p door.PromptRef) {
	d.w.Prompts.Close(prompts.ID(prompts.Kind(p.Kind), p.Ref))
}
