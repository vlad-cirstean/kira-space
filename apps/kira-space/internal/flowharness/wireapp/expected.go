package wireapp

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
)

// DefaultPanelSizes is what a new profile's modes must hold, written out rather than asked of the
// backend's own code.
func DefaultPanelSizes() model.PanelSizes {
	return model.PanelSizes{Project: model.ProjectSize{Width: 260}, Operations: model.OperationsSize{Height: 200}}
}

// QuitPrompts is the quit prompts the app has pending.
func (a *App) QuitPrompts() []prompts.Routed {
	a.t.Helper()
	list, err := a.W.PromptsSvc.List()
	if err != nil {
		a.t.Fatal(err)
	}
	var out []prompts.Routed
	for _, p := range list {
		if p.Kind == prompts.KindQuit {
			out = append(out, p)
		}
	}
	return out
}
