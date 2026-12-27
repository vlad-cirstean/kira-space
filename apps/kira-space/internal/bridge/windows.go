package bridge

import (
	"github.com/kirathecat/kira-studio/internal/windowsvc"
)

// WindowsService is the shim over windowsvc.Service: genwire takes a service's wire module from
// its type's package, so embedding keeps it app-local.
type WindowsService struct {
	*windowsvc.Service
}
