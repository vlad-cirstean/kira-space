package appstorage

import (
	"encoding/json"
	"errors"
	"fmt"

	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// ErrInvalidTab marks a tab record ValidateTab refused; SaveWindowTabs reports it as E_CONTRACT.
var ErrInvalidTab = errors.New("invalid tab")

// ErrTabOwnedElsewhere means a save named a tab id that another window owns.
var ErrTabOwnedElsewhere = errors.New("appstorage: tab id belongs to another window")

// IsJSONObject reports whether raw is a JSON object (not a bare array or scalar): both apps' TabRecord `state` column must
// round-trip a Record shape.
func IsJSONObject(raw []byte) bool {
	var v any
	if err := json.Unmarshal(raw, &v); err != nil {
		return false
	}
	_, ok := v.(map[string]any)
	return ok
}

// TabFields is the envelope both apps' TabRecord types share; ValidateTab checks only it, each model keeps its own extra
// fields and kind table.
type TabFields struct {
	ID          string
	Path        string
	Kind        string
	State       json.RawMessage
	WorkspaceID *string
}

// ValidateTab asserts the envelope TabsRepo.List enforces on read (renderable kind, JSON-object state) plus the non-empty
// identity fields no SQL constraint covers. isRenderable is the caller's RenderableTabKinds lookup; requireWorkspace says whether the kind needs a WorkspaceID.
func ValidateTab(t TabFields, isRenderable, requireWorkspace func(kind string) bool) error {
	if err := validateTab(t, isRenderable, requireWorkspace); err != nil {
		return fmt.Errorf("%w: %w", ErrInvalidTab, err)
	}
	return nil
}

func validateTab(t TabFields, isRenderable, requireWorkspace func(kind string) bool) error {
	if t.ID == "" {
		return fmt.Errorf("model: tab: id is required")
	}
	if !ids.IsClientID(t.ID) {
		return fmt.Errorf("model: tab: id must be 1 to %d characters of letters, digits, _ : -", ids.MaxClientIDBytes)
	}
	if t.Path == "" {
		return fmt.Errorf("model: tab %q: path is required", t.ID)
	}
	if !isRenderable(t.Kind) {
		return fmt.Errorf("model: tab %q: unrecognised kind %q", t.ID, t.Kind)
	}
	if !IsJSONObject(t.State) {
		return fmt.Errorf("model: tab %q: state must be a JSON object", t.ID)
	}
	if requireWorkspace(t.Kind) && (t.WorkspaceID == nil || *t.WorkspaceID == "") {
		return fmt.Errorf("model: tab %q: workspaceId is required", t.ID)
	}
	return nil
}

// WindowExistsChecker is the one method CheckWindow/SaveWindowTabs need from an app's own
// *repos.WindowsRepo.
type WindowExistsChecker interface {
	Exists(key string) (bool, error)
}

// CheckWindow is List and Save's shared guard: a windowKey naming no `windows` row gets a real E_CONTRACT, not TabsRepo.Save's
// raw FOREIGN KEY failure; List has no such constraint, so it checks up front for a consistent error.
func CheckWindow(windows WindowExistsChecker, windowKey string) error {
	ok, err := windows.Exists(windowKey)
	if err != nil {
		return ipcerr.Internal(err.Error())
	}
	if !ok {
		return ipcerr.Contract("unknown window: %s", windowKey)
	}
	return nil
}

// TabsSaver is the one method SaveWindowTabs needs from an app's *repos.TabsRepo; generic over each app's distinct
// storage/model.TabRecord, so it cannot be a plain interface.
type TabsSaver[T any] interface {
	Save(windowKey string, records []T) error
}

// TabsLister is the one method ListWindowTabs needs from an app's own *repos.TabsRepo.
type TabsLister[T any] interface {
	List(windowKey string) ([]T, error)
}

// SaveWindowTabs is both apps' own bridge.TabsService.Save: CheckWindow's guard, then
// persist.
func SaveWindowTabs[T any](windows WindowExistsChecker, tabs TabsSaver[T], windowKey string, records []T) error {
	if err := CheckWindow(windows, windowKey); err != nil {
		return err
	}
	return mapTabErr(tabs.Save(windowKey, records))
}

// mapTabErr turns a tab repo error into its IPC error: ownership and validation faults are
// E_CONTRACT, anything else internal.
func mapTabErr(err error) error {
	switch {
	case err == nil:
		return nil
	case errors.Is(err, ErrTabOwnedElsewhere):
		return ipcerr.Contract("tab id belongs to another window")
	case errors.Is(err, ErrInvalidTab):
		return ipcerr.Contract("%s", err.Error())
	}
	return ipcerr.Internal(err.Error())
}

// TabMove is one tab of a move. Persist false writes no row for dst (incognito, session kinds).
type TabMove[T any] struct {
	Rec     T
	Persist bool
}

// TabsMover is the one method MoveWindowTabs needs from an app's own *repos.TabsRepo.
type TabsMover[T any] interface {
	Move(src, dst string, moves []TabMove[T]) error
}

// MoveWindowTabs re-keys tabs from window src to window dst in one repo transaction: all or none.
func MoveWindowTabs[T any](windows WindowExistsChecker, tabs TabsMover[T], src, dst string, moves []TabMove[T]) error {
	if err := CheckWindow(windows, src); err != nil {
		return err
	}
	if err := CheckWindow(windows, dst); err != nil {
		return err
	}
	return mapTabErr(tabs.Move(src, dst, moves))
}

// ListWindowTabs is both apps' own bridge.TabsService.List: CheckWindow's guard, then the
// list itself.
func ListWindowTabs[T any](windows WindowExistsChecker, tabs TabsLister[T], windowKey string) ([]T, error) {
	if err := CheckWindow(windows, windowKey); err != nil {
		return nil, err
	}
	return ipcerr.InternalResult(tabs.List(windowKey))
}
