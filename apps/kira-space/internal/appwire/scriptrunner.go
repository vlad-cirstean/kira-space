package appwire

import (
	"errors"
	"log/slog"
	"slices"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentrunner"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// reattachScripts reconnects the terminal scripts the local runner kept through the last quit and
// returns their run ids, which Recover then leaves running. A script the runner lost is not
// returned, so Recover ends it as a restart. It runs before Recover.
func (w *Wired) reattachScripts(runs *scriptruns.Service, registry *terminal.Registry, emitter appevent.Emitter) []string {
	if w.AgentFleet == nil {
		return nil
	}
	live, err := runs.Runs.ListRunningTerminal()
	if err != nil {
		slog.Warn("script runs: list running terminals", "scope", "scriptruns", "err", err)
		return nil
	}
	svc := &terminal.Service{Emit: emitter, Registry: registry}
	var kept []string
	for _, run := range live {
		be, _, err := w.AgentFleet.Local.ReattachScript(run.TerminalID, run.Cwd)
		if err != nil {
			if !errors.Is(err, agentrunner.ErrGone) {
				slog.Warn("script runs: reattach", "scope", "scriptruns", "run", run.ID, "err", err)
			}
			continue
		}
		_, err = svc.Reattach(terminal.OpenParams{
			ID: run.TerminalID, Cwd: run.Cwd, Cols: 80, Rows: 24, Script: true, RunID: run.ID, Backend: be,
			OnEnd: func(code int, cause terminal.CloseCause) { runs.Exited(run.TerminalID, code, cause) },
		}, run.TerminalID, func(b []byte) { runs.Output(run.TerminalID, b) }, nil)
		if err != nil {
			slog.Warn("script runs: register reattached terminal", "scope", "scriptruns", "run", run.ID, "err", err)
			released := make(chan struct{})
			close(released)
			be.Stop(terminal.CauseUser, released)
			continue
		}
		runs.Adopt(run)
		kept = append(kept, run.ID)
	}
	// A run that settles as a restart must not leave its child on the runner.
	var keptTerminals []string
	for _, run := range live {
		if slices.Contains(kept, run.ID) {
			keptTerminals = append(keptTerminals, run.TerminalID)
		}
	}
	w.AgentFleet.Local.StopStrayScripts(keptTerminals)
	return kept
}
