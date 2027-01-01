//go:build kiratest

package secrets

// DevelopmentKey is the insecure fallback's key, for a test build that hands a key to another
// process.
func DevelopmentKey() []byte { return developmentKey() }
