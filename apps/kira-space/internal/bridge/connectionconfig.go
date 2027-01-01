package bridge

import (
	"errors"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/internal/appevent"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

const maxConnectionSecretBytes = 64 << 10

// ConnectionConfigChangedEvent is an empty object: a window re-fetches the configs.
type ConnectionConfigChangedEvent struct{}

// ConnectionConfigService serves connection config files: status, text, secret names (never
// values), write-only secret edits.
type ConnectionConfigService struct {
	Deps blockcore.Deps
	// Files is the connections folder.
	Files *connfiles.Loader
}

type ConnectionFileArgs struct {
	File string `json:"file"`
}

// ConnectionSaveFileArgs saves one file's text; BaseHash hashes the text the edit started from.
type ConnectionSaveFileArgs struct {
	File     string `json:"file"`
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

// ConnectionSecretArgs saves one secret; the value is write-only, no method returns it.
type ConnectionSecretArgs struct {
	Kind  string `json:"kind"`
	Name  string `json:"name"`
	Value string `json:"value"`
}

func (s *ConnectionConfigService) View() (connfiles.View, error) {
	v, err := s.Files.View()
	if err != nil {
		return connfiles.View{}, ipcerr.InternalErr(err)
	}
	return v, nil
}

func (s *ConnectionConfigService) File(args ConnectionFileArgs) (connfiles.FileDetail, error) {
	if args.File == "" {
		return connfiles.FileDetail{}, ipcerr.Required("file")
	}
	d, err := s.Files.File(args.File)
	if err != nil {
		return connfiles.FileDetail{}, connfiles.IPCError(err)
	}
	return d, nil
}

// SaveFile writes the text, saving invalid text too with its problem; last good content keeps
// serving.
func (s *ConnectionConfigService) SaveFile(args ConnectionSaveFileArgs) (connfiles.FileDetail, error) {
	if args.File == "" {
		return connfiles.FileDetail{}, ipcerr.Required("file")
	}
	if args.BaseHash == "" {
		return connfiles.FileDetail{}, ipcerr.Required("baseHash")
	}
	d, err := s.Files.SaveFile(args.File, args.BaseHash, args.Text)
	if err != nil {
		return connfiles.FileDetail{}, connfiles.IPCError(err)
	}
	return d, nil
}

// DeleteFile removes a file that never held a valid connection; others use Connections.Delete.
func (s *ConnectionConfigService) DeleteFile(args ConnectionFileArgs) error {
	if args.File == "" {
		return ipcerr.Required("file")
	}
	if err := s.Files.DeleteFile(args.File); err != nil {
		if errors.Is(err, connfiles.ErrExists) {
			return ipcerr.BadRequest(err.Error())
		}
		return connfiles.IPCError(err)
	}
	s.Deps.Out.Events.Emit(ChannelConnectionConfigChanged, ConnectionConfigChangedEvent{})
	return nil
}

// ConnectionFormArgs is one form call: the draft text and the edits to apply to it.
type ConnectionFormArgs struct {
	File  string          `json:"file"`
	Text  string          `json:"text"`
	Edits []configfs.Edit `json:"edits"`
}

// Form applies the form's edits to the draft and decodes it, writing nothing.
func (s *ConnectionConfigService) Form(args ConnectionFormArgs) (configfs.FormResult, error) {
	if args.File == "" {
		return configfs.FormResult{}, ipcerr.Required("file")
	}
	if len(args.Text) > configfs.MaxFileBytes {
		return configfs.FormResult{}, ipcerr.BadRequest(configfs.ErrTooLarge.Error())
	}
	res := s.Files.Form(args.File, args.Text, args.Edits)
	if len(res.Text) > configfs.MaxFileBytes {
		return configfs.FormResult{}, ipcerr.BadRequest(configfs.ErrTooLarge.Error())
	}
	return res, nil
}

func validSecret(kind, name string) error {
	if !slices.Contains(connfiles.Kinds, kind) {
		return ipcerr.Contract("invalid secret kind")
	}
	if !connfiles.ValidSecretName(name) {
		return ipcerr.BadRequest(i18n.T("backend.core.agentSettings.secretName.body", nil))
	}
	return nil
}

// SetSecret seals one secret value under name; a store that cannot seal keeps its E_SECRET_STORE
// code.
func (s *ConnectionConfigService) SetSecret(args ConnectionSecretArgs) (connfiles.View, error) {
	if err := validSecret(args.Kind, args.Name); err != nil {
		return connfiles.View{}, err
	}
	if len(args.Value) == 0 || len(args.Value) > maxConnectionSecretBytes || strings.ContainsRune(args.Value, 0) {
		return connfiles.View{}, ipcerr.BadRequest(i18n.T("backend.core.agentSettings.secretValue.body", nil))
	}
	if err := s.Files.PutSecret(args.Kind, args.Name, args.Value); err != nil {
		return connfiles.View{}, ipcerr.Wrap(err)
	}
	s.Deps.Out.Events.Emit(ChannelConnectionConfigChanged, ConnectionConfigChangedEvent{})
	return s.View()
}

// ConnectionFiltersChangedEvent is ChannelConnectionFiltersChanged's payload: a connection's left
// panel visibility after its file changed it.
type ConnectionFiltersChangedEvent struct {
	ConnectionID string               `json:"connectionId"`
	Visibility   model.TreeVisibility `json:"visibility"`
}

// EmitConnectionChanges pushes what a connection file load or write made stale.
func EmitConnectionChanges(e appevent.Emitter, masks *maskrules.Service, review *maskreview.Service, ch connfiles.Changes) {
	for _, c := range ch.Items {
		if c.New == nil {
			continue
		}
		if c.Masks() {
			masks.Invalidate(c.ID)
			if rules, err := masks.List(c.ID); err == nil {
				e.Emit(ChannelMaskRulesChanged, MaskRulesChangedEvent{ConnectionID: c.ID, Rules: rules})
			}
		}
		if review != nil {
			review.FileChanged(c.ID)
		}
		if c.DDL() {
			e.Emit(ChannelSchemaChanged, model.ConnectionDDL{ConnectionID: c.ID, DDL: c.New.SchemaDDL})
		}
		if c.Tree() {
			e.Emit(ChannelConnectionFiltersChanged, ConnectionFiltersChangedEvent{ConnectionID: c.ID, Visibility: c.New.Visibility()})
		}
	}
	if !ch.Empty() {
		e.Emit(ChannelConnectionConfigChanged, ConnectionConfigChangedEvent{})
	}
}
