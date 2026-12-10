package mobileweb

import (
	"net/http"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
)

// PlanSettings is the slice of the desktop's ADE settings the phone Plan needs to order and band
// tasks like the desktop does; nothing else of the settings leaves the computer.
type PlanSettings struct {
	HistoryDays     int      `json:"historyDays"`
	OffDays         []string `json:"offDays"`
	WorkWeekendDays []string `json:"workWeekendDays"`
	WorkdayHours    float64  `json:"workdayHours"`
	SpanDayShare    float64  `json:"spanDayShare"`
}

// PlanSettingsFrom projects the stored ADE settings; empty lists encode as [], never null.
func PlanSettingsFrom(a model.AdeSettings) PlanSettings {
	return PlanSettings{
		HistoryDays: a.HistoryDays, OffDays: nonNil(a.OffDays), WorkWeekendDays: nonNil(a.WorkWeekendDays),
		WorkdayHours: a.WorkdayHours, SpanDayShare: a.SpanDayShare,
	}
}

func nonNil(v []string) []string {
	if v == nil {
		return []string{}
	}
	return v
}

func (s *Server) handlePlanSettings(w http.ResponseWriter, _ *http.Request, _ repos.MobileDeviceRow) {
	if s.cfg.PlanSettings == nil {
		writeJSON(w, http.StatusOK, PlanSettingsFrom(model.DefaultAdeSettings()))
		return
	}
	v, err := s.cfg.PlanSettings()
	if err != nil {
		writeServiceError(w, err)
		return
	}
	v.OffDays, v.WorkWeekendDays = nonNil(v.OffDays), nonNil(v.WorkWeekendDays)
	writeJSON(w, http.StatusOK, v)
}
