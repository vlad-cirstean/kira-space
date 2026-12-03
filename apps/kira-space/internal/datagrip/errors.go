// Package datagrip imports connections from a DataGrip project's .idea/dataSources*.xml, reading
// passwords from the macOS Keychain, the only backend supported.
package datagrip

// Closed enum of skip, refusal and warning reasons, rendered in the UI and counted in the report;
// each drops at most the password, the four Reason* codes above the line the row.
const (
	ReasonUnsupportedEngine          = "unsupported-engine"
	ReasonUnrepresentableURL         = "unrepresentable-url"
	ReasonSQLitePathNotAbsolute      = "sqlite-path-not-absolute"
	ReasonNoJDBCURL                  = "no-jdbc-url"
	ReasonPasswordNotSaved           = "password-not-saved"
	ReasonPasswordNotFound           = "password-not-found"
	ReasonCredentialStoreNotFound    = "credential-store-not-found"
	ReasonCredentialStoreUnsupported = "credential-store-unsupported"
	ReasonCredentialStoreLocked      = "credential-store-locked"
	ReasonSecretStorageUnavailable   = "secret-storage-unavailable"
	WarnNameTruncated                = "name-truncated"
	WarnSSHTunnelDropped             = "ssh-tunnel-dropped"
)

// RefusalError makes uncertainty fail loudly: a Code naming the case, a Message naming the file or
// version.
type RefusalError struct {
	Code    string
	Message string
}

func (e *RefusalError) Error() string { return e.Message }

// errPasswordNotFound is a clean miss (no entry, or an empty password), distinct from decode and
// decrypt failures; consumed only by keychain_darwin.go.
//
//nolint:unused // build-tag-only consumer, see above
var errPasswordNotFound = &RefusalError{
	Code:    ReasonPasswordNotFound,
	Message: "no password is stored for this data source",
}
