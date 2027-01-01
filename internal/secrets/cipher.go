package secrets

import (
	"crypto/aes"
	"crypto/cipher"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"fmt"
	"log/slog"
	"os"
	"runtime"
	"strings"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// The prefix bump turns a kira:v2: blob's AAD mismatch into a clear "re-enter it" message; no
// dual-read, kira:v1: and kira:v2: are refused.
const envelopePrefix = "kira:v3:"

// keySize is the AES-256 key length.
const keySize = 32

// Hardcoded on purpose: obfuscation under a key anyone can read, not encryption, as Chromium's
// basic_text. A file-backed keyring would look more secure than it is and would need a passphrase
// prompt in a headless container.
const insecureKeyMaterial = "kira-studio:v2:insecure-development-key"

type Cipher struct {
	status Status
	aead   cipher.AEAD // nil when status.Available is false
}

// New probes once and returns a Cipher whose Status never changes for the process lifetime
// (secret-cipher.ts's createSecretCipher, called once after startup).
func New() *Cipher {
	return build(probe(runtime.GOOS, os.Getenv("KIRA_INSECURE_SECRETS"), loadOrCreateKey))
}

// NewInsecure is for test harnesses only: it never reads the OS keychain, which blocks on a CI
// runner prompt.
func NewInsecure(available bool) *Cipher {
	env := ""
	if available {
		env = "1"
	}
	return build(probe("linux", env, nil))
}

// FromKey builds the cipher of a process that gets the key from another instead of reading it. An
// available status takes a 32-byte key, an unavailable one none. It never touches a keychain.
func FromKey(status Status, key []byte) (*Cipher, error) {
	want := 0
	if status.Available {
		want = keySize
	}
	if len(key) != want {
		return nil, fmt.Errorf("secrets: a key of %d bytes where %d are needed", len(key), want)
	}
	if !status.Available && status.Reason == nil {
		status.Reason = reason(unavailableReason())
	}
	return build(status, key), nil
}

func build(status Status, key []byte) *Cipher {

	suffix := ""
	if status.InsecureFallback {
		suffix = " — Linux development fallback (KIRA_INSECURE_SECRETS=1): credentials are obfuscated with a hardcoded key, not a real keychain"
	}
	if status.InsecureFallback {
		slog.Warn("secret storage", "scope", "secrets", "backend", status.Backend, "available", status.Available, "note", suffix)
	} else {
		slog.Info("secret storage", "scope", "secrets", "backend", status.Backend, "available", status.Available)
	}

	c := &Cipher{status: status}
	if status.Available {
		block, err := aes.NewCipher(key)
		if err != nil {
			panic(fmt.Sprintf("secrets: invalid key length: %v", err))
		}
		aead, err := cipher.NewGCM(block)
		if err != nil {
			panic(fmt.Sprintf("secrets: invalid GCM configuration: %v", err))
		}
		c.aead = aead
	}
	return c
}

func (c *Cipher) Status() Status { return c.status }

// An attacker who can write ~/.kira-space/kira.db but cannot read the Keychain item cannot move a
// connections.password ciphertext into an api_variables.secret_value row and get it decrypted
// through the lower-friction variables Reveal gate.
//
// AAD binds to kind, not row: ConnectionsRepo.InsertDuplicateWithSecret and
// VariablesRepo.DuplicateEnvironment copy a raw ciphertext between rows of one kind without the
// cipher, and a per-row AAD would break both. VariablesRepo.recordHistory copies across kinds, so
// it re-seals under ScopeVariableHistory.
func (c *Cipher) Encrypt(scope Scope, plain string) (string, error) {
	if !scope.valid() {
		return "", ipcerr.Contract("%q is not a known secret scope", scope)
	}
	if !c.status.Available {
		return "", ipcerr.SecretStore(*c.status.Reason)
	}
	nonce := make([]byte, c.aead.NonceSize())
	if _, err := rand.Read(nonce); err != nil {
		return "", ipcerr.T(ipcerr.CodeSecretStore, "backend.core.secrets.nonceFailed.error", map[string]string{"detail": err.Error()})
	}
	sealed := c.aead.Seal(nonce, nonce, []byte(plain), scope.aad())
	return envelopePrefix + base64.StdEncoding.EncodeToString(sealed), nil
}

func (c *Cipher) Decrypt(scope Scope, stored string) (string, error) {
	if !scope.valid() {
		return "", ipcerr.Contract("%q is not a known secret scope", scope)
	}
	if !strings.HasPrefix(stored, envelopePrefix) {
		// No plaintext passthrough: a non-enveloped value is an error naming the problem, never
		// returned verbatim.
		return "", ipcerr.T(ipcerr.CodeSecretStore, "backend.core.secrets.unknownEnvelope.body", nil)
	}
	if !c.status.Available {
		return "", ipcerr.SecretStore(*c.status.Reason)
	}

	raw, err := base64.StdEncoding.DecodeString(stored[len(envelopePrefix):])
	if err != nil {
		return "", decryptFailure(err)
	}
	nonceSize := c.aead.NonceSize()
	if len(raw) < nonceSize {
		return "", decryptFailure(fmt.Errorf("ciphertext too short"))
	}
	nonce, sealed := raw[:nonceSize], raw[nonceSize:]
	plain, err := c.aead.Open(nil, nonce, sealed, scope.aad())
	if err != nil {
		return "", decryptFailure(err)
	}
	return string(plain), nil
}

func decryptFailure(err error) error {
	return ipcerr.T(ipcerr.CodeSecretStore, "backend.core.secrets.decryptFailed.error", map[string]string{"detail": err.Error()})
}

// developmentKey is the insecure fallback's key.
func developmentKey() []byte {
	sum := sha256.Sum256([]byte(insecureKeyMaterial))
	return sum[:]
}

func probe(goos, insecureEnv string, loadKey func() ([]byte, error)) (Status, []byte) {
	switch goos {
	case "darwin":
		key, err := loadKey()
		if err != nil {
			return Status{Available: false, Backend: BackendUnavailable, Reason: reason(darwinUnavailableReason())}, nil
		}
		return Status{Available: true, Backend: BackendKeychain}, key
	case "linux":
		if insecureEnv != "" && insecureEnv != "0" && insecureEnv != "false" {
			return Status{Available: true, Backend: BackendBasicText, InsecureFallback: true}, developmentKey()
		}
		return Status{Available: false, Backend: BackendUnavailable, Reason: reason(linuxUnavailableReason())}, nil
	default:
		return Status{Available: false, Backend: BackendUnavailable, Reason: reason(otherPlatformReason())}, nil
	}
}
