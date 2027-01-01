package environments

import (
	"context"
	"errors"
	"fmt"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/reveal"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// revealReason mirrors connections.revealReason — LAContext.evaluatePolicy's localizedReason.
const revealReason = "reveal a saved variable value."

// The four reveal outcomes of connections.RevealResult, redeclared rather than imported.
const (
	OutcomeRevealed             = "revealed"
	OutcomeCancelled            = "cancelled"
	OutcomeConfirmationRequired = "confirmation-required"
	OutcomeError                = "error"
)

// RevealResult never carries a value except on OutcomeRevealed.
type RevealResult struct {
	Value   *string `json:"value"`
	Error   *string `json:"error"`
	Outcome string  `json:"outcome"`
}

// Reveal never errors: every failure comes back as a RevealResult with its own Outcome.
func (s *Service) Reveal(variableID string, confirmed bool) RevealResult {
	if variableID == "" {
		msg := "variableId is required"
		return RevealResult{Outcome: OutcomeError, Error: &msg}
	}
	return s.reveal(revealReason, variableID, confirmed, s.revealVariable, "variable")
}

// RevealHistory is Reveal for a variable's history: an old value is as sensitive as the current
// one.
func (s *Service) RevealHistory(historyID string, confirmed bool) RevealResult {
	if historyID == "" {
		msg := "historyId is required"
		return RevealResult{Outcome: OutcomeError, Error: &msg}
	}
	return s.reveal(revealReason, historyID, confirmed, s.revealHistoryValue, "variable history entry")
}

// revealVariable opens the secret a variable row points at, in the environments or the collection
// rows; an unset secret is an error the caller turns into an error result.
func (s *Service) revealVariable(variableID string) (string, error) {
	store := s.deps.EnvSecrets
	ref, err := s.deps.Env.SecretRefOf(variableID)
	if errors.Is(err, repos.ErrNoVariableRow) {
		store = s.deps.CollSecrets
		ref, err = s.deps.Collections.SecretRefOf(variableID)
	}
	if err != nil {
		return "", err
	}
	v, err := store.Reveal(ref)
	if errors.Is(err, configfs.ErrSecretMissing) {
		return "", fmt.Errorf("the secret %s is not set", ref)
	}
	return v, err
}

// revealHistoryValue decrypts one history entry's sealed value from whichever table holds it.
func (s *Service) revealHistoryValue(historyID string) (string, error) {
	v, err := s.deps.Env.RevealHistoryValue(historyID)
	if errors.Is(err, repos.ErrNoVariableRow) {
		return s.deps.Collections.RevealHistoryValue(historyID)
	}
	return v, err
}

func (s *Service) reveal(reason, id string, confirmed bool, decrypt func(string) (string, error), subject string) RevealResult {
	outcome, value, err := reveal.Gated(context.Background(), s.deps.Auth, reason, confirmed, func() (*string, error) {
		v, err := decrypt(id)
		if err != nil {
			return nil, err
		}
		return &v, nil
	})
	switch outcome {
	case reveal.AuthError:
		msg := ipcerr.Message(err)
		slog.Warn("local authentication errored before reveal", "scope", "environments", "subject", subject, "id", id, "err", msg)
		return RevealResult{Outcome: OutcomeError, Error: &msg}
	case reveal.Cancelled:
		// The user cancelled on purpose: no message, that would nag.
		return RevealResult{Outcome: OutcomeCancelled}
	case reveal.ConfirmationRequired:
		return RevealResult{Outcome: OutcomeConfirmationRequired}
	case reveal.FetchError:
		msg := err.Error()
		slog.Warn("reveal failed", "scope", "environments", "subject", subject, "id", id, "err", msg)
		return RevealResult{Outcome: OutcomeError, Error: &msg}
	}
	// Log the subject, never the value (same as connections.Service.Reveal).
	slog.Info("secret revealed", "scope", "environments", "subject", subject, "id", id)
	return RevealResult{Outcome: OutcomeRevealed, Value: value}
}
