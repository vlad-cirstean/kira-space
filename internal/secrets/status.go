// Package secrets is the Go analogue of src/main/secret-cipher.ts: one AES-256-GCM key in the macOS
// Keychain, a kira:v3: envelope in connections.password, and the SecretStorageStatus probe.
package secrets

import (
	"runtime"

	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// Backend values mirror packages/shared/domain/secrets.ts's secretStorageStatusSchema.
const (
	BackendKeychain    = "keychain"
	BackendBasicText   = "basic_text"
	BackendUnavailable = "unavailable"
)

// Status mirrors secretStorageStatusSchema byte for byte — the shape
// apps/kira-space/internal/studiotmp/bridge/connections.go carried as a stub; this is that struct.
type Status struct {
	Available        bool    `json:"available"`
	Backend          string  `json:"backend"`
	InsecureFallback bool    `json:"insecureFallback"`
	Reason           *string `json:"reason"`
}

func reason(s string) *string { return &s }

func darwinUnavailableReason() string {
	return i18n.T("backend.core.secrets.darwinUnavailable.body", nil)
}

func linuxUnavailableReason() string {
	return i18n.T("backend.core.secrets.linuxUnavailable.body", map[string]string{"variable": "KIRA_INSECURE_SECRETS"})
}

func otherPlatformReason() string {
	return i18n.T("backend.core.secrets.otherPlatformUnavailable.body", nil)
}

// unavailableReason is this platform's reason, for a status that came without one.
func unavailableReason() string {
	switch runtime.GOOS {
	case "darwin":
		return darwinUnavailableReason()
	case "linux":
		return linuxUnavailableReason()
	default:
		return otherPlatformReason()
	}
}
