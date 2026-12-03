package bridge

import (
	"context"
	"errors"
	"log/slog"

	"github.com/kirathecat/kira-studio/internal/appupdate"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// UpdateStatus carries no URL and no error string: the renderer never supplies or receives a URL (appupdate security
// note), and a failed poll is silence (Check reports one). InstallLogPath is display only, never sent back as a URL.
type UpdateStatus struct {
	UpdateAvailable bool   `json:"updateAvailable"`
	CurrentVersion  string `json:"currentVersion"`
	TargetVersion   string `json:"targetVersion"`
	NewestVersion   string `json:"newestVersion"`
	InstallLogPath  string `json:"installLogPath"`
}

// UpdateService is Status (polled by the renderer), Check (the menu's forced check), InstallUpdate (the dialog's
// Update button) and CancelInstall (its Cancel button while installing).
type UpdateService struct {
	Checker   *appupdate.Checker
	Installer *appupdate.Installer
	// Quit is shell.Quitter.RequestQuit, assigned once that exists (main.go's own ordering knot).
	Quit func()
}

func toWireUpdateStatus(r appupdate.Result, logPath string) UpdateStatus {
	return UpdateStatus{
		UpdateAvailable: r.UpdateAvailable,
		CurrentVersion:  r.CurrentVersion,
		TargetVersion:   r.TargetVersion,
		NewestVersion:   r.NewestVersion,
		InstallLogPath:  logPath,
	}
}

// Status blocks on the network only when a check is due, never on the boot critical path: the renderer calls it after mount.
func (s *UpdateService) Status(ctx context.Context) (UpdateStatus, error) {
	return toWireUpdateStatus(s.Checker.Status(ctx), s.Installer.DisplayLogPath()), nil
}

// Check fetches now, bypassing the cache, and reports a failed check, which Status keeps silent.
// A dev build has nothing to compare against, so it answers the not-a-release-build error.
func (s *UpdateService) Check(ctx context.Context) (UpdateStatus, error) {
	res, err := s.Checker.Check(ctx)
	switch {
	case errors.Is(err, appupdate.ErrNotReleaseBuild):
		return UpdateStatus{}, ipcerr.T(ipcerr.CodeConflict, "backend.core.appUpdate.notRelease.body", nil)
	case err != nil:
		slog.Warn("appupdate: manual check failed", "scope", "appupdate", "err", err)
		return UpdateStatus{}, ipcerr.T(ipcerr.CodeUnavailable, "backend.core.appUpdate.checkFailed.body", map[string]string{"cause": appupdate.FailureCause(err)})
	}
	return toWireUpdateStatus(res, s.Installer.DisplayLogPath()), nil
}

// InstallUpdate re-checks availability (cached; Check is the forced fetch), stages the update through the detached
// installer, then quits so it can swap the bundle. A dev build's Status is never UpdateAvailable, so it never reaches Stage.
func (s *UpdateService) InstallUpdate(ctx context.Context) error {
	st := s.Checker.Status(ctx)
	if !st.UpdateAvailable {
		return ipcerr.T(ipcerr.CodeConflict, "backend.core.appUpdate.noNewerRelease.body", nil)
	}
	if err := s.Installer.Stage(ctx, "v"+st.TargetVersion); err != nil {
		return err
	}
	go s.Quit() // after this call's own reply has gone out, not racing it
	return nil
}

// CancelInstall aborts an install in progress. A no-op once the installer has already handed off
// (the script owns the bundle swap from that point on).
func (s *UpdateService) CancelInstall() error {
	s.Installer.Cancel()
	return nil
}
