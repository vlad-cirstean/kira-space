package appwire

import (
	"context"
	"encoding/json"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

type settingsDoor struct{ w *Wired }

func (d settingsDoor) Get(context.Context, door.Empty) (door.Settings, error) {
	s, err := d.w.Repos.Settings.GetAll()
	if err != nil {
		return door.Settings{}, ipcerr.InternalErr(err)
	}
	return doorSettings(s)
}

func doorSettings(s model.Settings) (door.Settings, error) {
	m := s.DbMcp
	rules, err := json.Marshal(m.ExecRules)
	if err != nil {
		return door.Settings{}, ipcerr.InternalErr(err)
	}
	defaults, err := json.Marshal(m.ExecDefaults)
	if err != nil {
		return door.Settings{}, ipcerr.InternalErr(err)
	}
	review, err := json.Marshal(m.ExecReview)
	if err != nil {
		return door.Settings{}, ipcerr.InternalErr(err)
	}
	return door.Settings{
		Api: door.ApiSettings(s.Api),
		DbMcp: door.DbMcpSettings{
			ServerEnabled: m.ServerEnabled, PreviewResponses: m.PreviewResponses, FocusOnApproval: m.FocusOnApproval,
			ExecRules: rules, ExecDefaults: defaults, ExecReview: review, ExecRulesInvalid: m.ExecRulesInvalid,
			KeptRetentionMinutes: m.KeptRetentionMinutes, ExecTool: m.ExecTool, ExecUnknown: m.ExecUnknown,
		},
		CacheBudgetMb: s.Cache.L2BudgetMb, ExpensiveQueryRows: s.Advanced.ExpensiveQueryRows,
		LogLevel: s.Advanced.GitLogLevel,
	}, nil
}

// blockSettingsSaved pushes a save to the block.
func (w *Wired) blockSettingsSaved(m model.Settings) {
	s, err := doorSettings(m)
	if err == nil {
		_, err = w.blockIn.Settings.Changed(context.Background(), s)
	}
	if err != nil {
		slog.Warn("tell the block of saved settings", "scope", "settings", "err", err)
	}
}

// SetServerEnabled takes the settings window's own path, which tells the windows once.
func (d settingsDoor) SetServerEnabled(_ context.Context, v door.ServerEnabled) (door.Empty, error) {
	_, err := d.w.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{
		DbMcp: &model.DbMcpPatch{ServerEnabled: &v.Enabled},
	}})
	return door.Empty{}, err
}
