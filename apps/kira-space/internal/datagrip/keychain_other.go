//go:build !(darwin && cgo)

package datagrip

import (
	"runtime"
)

// keychainSupported lets Scan classify a row's passwordOutlook without ever calling the query below
// — a compile-time platform fact, not an I/O probe.
const keychainSupported = false

// readKeychainPassword has no implementation outside darwin+cgo (Linux's libsecret needs cgo and this repo's Go is cgo-free;
// Windows is not shipped): both refuse by name, since "not found" would be indistinguishable from a real miss.
func readKeychainPassword(uuid string) (password, username string, err error) {
	if runtime.GOOS == "windows" {
		return "", "", &RefusalError{
			Code:    ReasonCredentialStoreUnsupported,
			Message: "Kira Space does not ship on Windows, so the DataGrip password store there (CRYPT_32/DPAPI) can never be read here.",
		}
	}
	return "", "", &RefusalError{
		Code: ReasonCredentialStoreUnsupported,
		Message: "the system keychain is not reachable on " + runtime.GOOS + " in this build — the default " +
			"Linux backend (freedesktop Secret Service) needs libsecret over cgo, which Kira Space's Go " +
			"code does not use. Set DataGrip's Passwords setting to \"In KeePass\" and re-save this " +
			"password to make the import work here.",
	}
}
