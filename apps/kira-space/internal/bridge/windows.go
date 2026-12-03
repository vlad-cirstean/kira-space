package bridge

import (
	"github.com/kirathecat/kira-studio/internal/windowsvc"
)

// WindowsService is the binding-name shim over windowsvc.Service: Wails builds a call's FQN from the registered
// type's package, promoted methods included, so embedding keeps binding names app-local.
type WindowsService struct {
	*windowsvc.Service
}
