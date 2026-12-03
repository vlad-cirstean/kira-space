package bridge

import (
	"github.com/kirathecat/kira-studio/internal/windowsvc"
)

// WindowsService is the binding-name shim over windowsvc.Service: Wails builds FQNs from the
// registered type's package, so embedding keeps names app-local.
type WindowsService struct {
	*windowsvc.Service
}
