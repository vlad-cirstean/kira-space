package secrets

// KeyState is the outcome of ReadKey.
type KeyState string

const (
	// KeyOK is an item read, or made.
	KeyOK KeyState = "ok"
	// KeyMissing is no item, and none made.
	KeyMissing KeyState = "missing"
	// KeyRefused is a person's refusal at the system prompt.
	KeyRefused KeyState = "refused"
	// KeyLocked is a keychain that may not prompt now.
	KeyLocked KeyState = "locked"
	// KeyMalformed is an item that is not a key.
	KeyMalformed KeyState = "malformed"
	// KeyFailed is any other fault, a system with no keychain included.
	KeyFailed KeyState = "failed"
)
