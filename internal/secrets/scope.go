package secrets

// Scope is the kind of secret a ciphertext was sealed for, used as AES-GCM additional data so it
// decrypts only for its column kind.
//
// These strings are a storage format: changing one orphans every secret under it, as changing
// envelopePrefix does; cipher_test.go freezes them.
type Scope string

const (
	ScopeConnection      Scope = "connection"
	ScopeVariable        Scope = "variable"
	ScopeVariableHistory Scope = "variable-history"
	// ScopeMaskKey is M5's per-connection correlation key, connections.mask_correlation_key,
	// touched only by repos.MaskKeysRepo.
	ScopeMaskKey Scope = "mask-key"
	// ScopeConnectionURI seals the whole connection URI — connections.uri, read and written
	// only by repos.SecretsRepo.
	ScopeConnectionURI Scope = "connection-uri"
	// ScopeScriptParam seals a Runs secret param's value: secret_values rows owned by a custom
	// script, accessed only through Store.
	ScopeScriptParam Scope = "script-param"
	// ScopeAgentCredential seals a credential an agent setting references: kira.db secret_values
	// rows, owner "agent", accessed only through Store.
	ScopeAgentCredential Scope = "agent-credential"
	// ScopeRunMask seals the secret values a background run masks its output with, for the run's
	// life: secret_values rows owned by the run id, accessed only through SealMask and OpenMask.
	ScopeRunMask Scope = "run-mask"
)

func (s Scope) valid() bool {
	switch s {
	case ScopeConnection, ScopeVariable, ScopeVariableHistory, ScopeMaskKey, ScopeConnectionURI, ScopeScriptParam, ScopeAgentCredential, ScopeRunMask:
		return true
	}
	return false
}

// aad is the scope qualified by the envelope prefix — "kira:v3:connection", etc. The prefix gives
// domain separation: a v3 ciphertext does not authenticate under a future kira:v4:.
func (s Scope) aad() []byte { return []byte(envelopePrefix + string(s)) }
