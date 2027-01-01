package wireapp

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appsettings"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
)

// SetHermetic sets agent.hermetic through SettingsService.Set, the way the UI does.
func (a *App) SetHermetic(t testing.TB, on bool) {
	t.Helper()
	patch := model.SettingsPatch{Agent: &model.AgentPatch{AgentPatch: appsettings.AgentPatch{Hermetic: &on}}}
	if _, err := a.W.Settings.Set(bridge.SettingsSetArgs{Patch: patch}); err != nil {
		t.Fatalf("set agent.hermetic: %v", err)
	}
}
