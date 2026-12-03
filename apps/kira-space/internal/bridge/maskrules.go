package bridge

import (
	"database/sql"
	"errors"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// MaskRulesService is the Privacy tab and header menu surface. Arguments are checked with ipcerr.BadRequest
// here; domain validation lives in maskrules.Service.Upsert.
type MaskRulesService struct {
	Deps appcore.Deps
}

// writeErr labels a rule/script write failure: caller-input problems (a validation error, an
// unknown id) are E_BAD_REQUEST, anything else (locked DB, full disk) is E_INTERNAL.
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

// MaskRulesListArgs is shared by every method below that needs nothing but a connection id.
type MaskRulesListArgs struct {
	ConnectionID string `json:"connectionId"`
}

func (s *MaskRulesService) List(args MaskRulesListArgs) ([]model.MaskRule, error) {
	if args.ConnectionID == "" {
		return nil, ipcerr.Required("connectionId")
	}
	return ipcerr.InternalResult(s.Deps.MaskRules.List(args.ConnectionID))
}

// MaskRulesChangedEvent is ChannelMaskRulesChanged's payload, written straight into each window's `['maskRules',
// connectionId]` cache. KeyRegenerated (RegenerateKey only) also makes windows drop their cached correlation key.
type MaskRulesChangedEvent struct {
	ConnectionID   string           `json:"connectionId"`
	Rules          []model.MaskRule `json:"rules"`
	KeyRegenerated bool             `json:"keyRegenerated"`
}

// broadcastRules re-lists connectionID's rules and emits them after every mutation, so a caller never reads
// a snapshot older than its write. Scoped to one connection since mask rules are per-connection state.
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
	// Removed by id alone: the connection must be resolved before the row is gone, so broadcastRules knows which
	// cache to refresh. (nil, nil) when the id is already gone (idempotent remove): nothing changed to broadcast.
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

// Counts maps every connection id with at least one rule to its rule count, for the Settings glance.
func (s *MaskRulesService) Counts() (map[string]int, error) {
	return ipcerr.InternalResult(s.Deps.MaskRules.Counts())
}

// CorrelationKey returns connectionID's hex-encoded correlation key ("" when none is needed): the one seam
// that sends the raw key to the renderer, for the grid preview's local tag computation.
func (s *MaskRulesService) CorrelationKey(args MaskRulesListArgs) (string, error) {
	if args.ConnectionID == "" {
		return "", ipcerr.Required("connectionId")
	}
	return ipcerr.InternalResult(s.Deps.MaskRules.CorrelationKeyHex(args.ConnectionID))
}
