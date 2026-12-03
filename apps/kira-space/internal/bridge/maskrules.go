package bridge

import (
	"database/sql"
	"errors"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// D MaskRulesService is the Privacy tab and header menu surface; arguments are checked with
// ipcerr.BadRequest here.
type MaskRulesService struct {
	Deps appcore.Deps
}

// writeErr labels write failures: caller-input problems are E_BAD_REQUEST, anything else
// E_INTERNAL.
func writeErr(err error) error {
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return ie
	}
	var ve *model.ValidationError
	if errors.As(err, &ve) || errors.Is(err, sql.ErrNoRows) {
		return ipcerr.BadRequest(err.Error())
	}
	return ipcerr.InternalErr(err)
}

// D MaskRulesListArgs serves every method needing only a connection id.
type MaskRulesListArgs struct {
	ConnectionID string `json:"connectionId"`
}

func (s *MaskRulesService) List(args MaskRulesListArgs) ([]model.MaskRule, error) {
	if args.ConnectionID == "" {
		return nil, ipcerr.Required("connectionId")
	}
	return ipcerr.InternalResult(s.Deps.MaskRules.List(args.ConnectionID))
}

// D MaskRulesChangedEvent is ChannelMaskRulesChanged's payload; KeyRegenerated (RegenerateKey only)
// makes windows drop their cached correlation key.
type MaskRulesChangedEvent struct {
	ConnectionID   string           `json:"connectionId"`
	Rules          []model.MaskRule `json:"rules"`
	KeyRegenerated bool             `json:"keyRegenerated"`
}

// broadcastRules re-lists connectionID's rules and emits them after each mutation, so no caller
// reads an older snapshot.
func (s *MaskRulesService) broadcastRules(connectionID string, keyRegenerated bool) {
	rows, err := s.Deps.MaskRules.List(connectionID)
	if err != nil {
		return
	}
	s.Deps.Events.Emit(ChannelMaskRulesChanged, MaskRulesChangedEvent{
		ConnectionID:   connectionID,
		Rules:          rows,
		KeyRegenerated: keyRegenerated,
	})
}

type MaskRulesUpsertArgs struct {
	ConnectionID string               `json:"connectionId"`
	Fields       model.MaskRuleFields `json:"fields"`
}

func (s *MaskRulesService) Upsert(args MaskRulesUpsertArgs) (model.MaskRule, error) {
	if args.ConnectionID == "" {
		return model.MaskRule{}, ipcerr.Required("connectionId")
	}
	rec, err := s.Deps.MaskRules.Upsert(args.ConnectionID, args.Fields)
	if err != nil {
		return model.MaskRule{}, writeErr(err)
	}
	s.broadcastRules(args.ConnectionID, false)
	return rec, nil
}

type MaskRulesDeleteArgs struct {
	ID string `json:"id"`
}

func (s *MaskRulesService) Delete(args MaskRulesDeleteArgs) error {
	if args.ID == "" {
		return ipcerr.Required("id")
	}
	// Resolve the connection before the row is gone, so broadcastRules knows which cache to
	// refresh; (nil, nil) when already gone.
	existing, err := s.Deps.Repos.MaskRules.Get(args.ID)
	if err != nil {
		return ipcerr.InternalErr(err)
	}
	if err := s.Deps.MaskRules.Remove(args.ID); err != nil {
		return writeErr(err)
	}
	if existing != nil {
		s.broadcastRules(existing.ConnectionID, false)
	}
	return nil
}

type MaskRulesRegenerateKeyArgs struct {
	ConnectionID string `json:"connectionId"`
}

func (s *MaskRulesService) RegenerateKey(args MaskRulesRegenerateKeyArgs) error {
	if args.ConnectionID == "" {
		return ipcerr.Required("connectionId")
	}
	if err := s.Deps.MaskRules.RegenerateKey(args.ConnectionID); err != nil {
		return ipcerr.InternalErr(err)
	}
	s.broadcastRules(args.ConnectionID, true)
	return nil
}

// D Counts maps connection id to rule count, for the Settings glance.
func (s *MaskRulesService) Counts() (map[string]int, error) {
	return ipcerr.InternalResult(s.Deps.MaskRules.Counts())
}

// D CorrelationKey returns connectionID's hex key, "" if none: the only seam sending it raw to the
// renderer.
func (s *MaskRulesService) CorrelationKey(args MaskRulesListArgs) (string, error) {
	if args.ConnectionID == "" {
		return "", ipcerr.Required("connectionId")
	}
	return ipcerr.InternalResult(s.Deps.MaskRules.CorrelationKeyHex(args.ConnectionID))
}
