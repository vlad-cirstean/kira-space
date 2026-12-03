// Package datagrip imports connections (and their saved passwords) from a JetBrains DataGrip project directory: it parses
// .idea/dataSources.xml and dataSources.local.xml and reads a data source's password from the macOS Keychain, the only backend supported.
package datagrip

// The closed enum of skip/refusal reasons and warnings, rendered by the UI and counted in the report. Each leaves the connection
// importable and drops only the password (the four Reason* codes above the line drop the row), never a silent wrong password.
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

// RefusalError is the "every uncertainty fails loudly" contract: a Code from the enum naming the case plus a Message naming the
// file/path/version, never a bare fallthrough, an empty password treated as success or a `_ = err`.
type RefusalError struct {
	Code    string
	Message string
}

func (e *RefusalError) Error() string { return e.Message }

// errPasswordNotFound is a clean miss (a readable store with no entry for this uuid, or an empty password), distinct from every
// decode/decrypt failure, which reports ReasonCredentialStoreUnsupported. Consumed only by keychain_darwin.go (darwin && cgo).
//
//nolint:unused // build-tag-only consumer, see above
var errPasswordNotFound = &RefusalError{
	Code:    ReasonPasswordNotFound,
	Message: "no password is stored for this data source",
}
