package secrets

import (
	"bytes"
	"encoding/base64"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/testx"
)

func availableCipher(t *testing.T) *Cipher {
	t.Helper()
	c, err := FromKey(Status{Available: true, Backend: BackendKeychain}, bytes.Repeat([]byte{0x01}, keySize))
	if err != nil {
		t.Fatalf("FromKey: %v", err)
	}
	return c
}

var asIpcErr = testx.AsIpcErr

func TestEncryptUsesAFreshNoncePerCall(t *testing.T) {
	c := availableCipher(t)
	const plain = "pässwörd 🔐"

	enc1, err := c.Encrypt(ScopeConnection, plain)
	if err != nil {
		t.Fatalf("Encrypt: %v", err)
	}
	enc2, err := c.Encrypt(ScopeConnection, plain)
	if err != nil {
		t.Fatalf("Encrypt again: %v", err)
	}
	if enc1 == enc2 {
		t.Error("two encryptions of the same value produced identical envelopes, want a fresh nonce")
	}
	if !strings.HasPrefix(enc1, "kira:v3:") {
		t.Errorf("Encrypt envelope = %q, want it to start with kira:v3:", enc1)
	}
	got, err := c.Decrypt(ScopeConnection, enc1)
	if err != nil || got != plain {
		t.Errorf("Decrypt = (%q, %v), want (%q, nil)", got, err, plain)
	}
}

// TestTamperDetectionFailsAuthentication: an altered nonce, ciphertext or tag, or a truncated blob,
// fails authentication with a named error, never decrypts to garbage.
func TestTamperDetectionFailsAuthentication(t *testing.T) {
	c := availableCipher(t)
	enc, err := c.Encrypt(ScopeConnection, "hunter2")
	if err != nil {
		t.Fatalf("Encrypt: %v", err)
	}
	raw, err := base64.StdEncoding.DecodeString(enc[len(envelopePrefix):])
	if err != nil {
		t.Fatalf("decode: %v", err)
	}

	tamper := func(b []byte, i int) string {
		cp := append([]byte(nil), b...)
		cp[i] ^= 0xFF
		return envelopePrefix + base64.StdEncoding.EncodeToString(cp)
	}

	tests := []struct {
		name  string
		value string
	}{
		{"flip nonce byte", tamper(raw, 0)},
		{"flip ciphertext byte", tamper(raw, 20)},
		{"flip tag byte", tamper(raw, len(raw)-1)},
		{"truncated", envelopePrefix + base64.StdEncoding.EncodeToString(raw[:len(raw)-5])},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			_, err := c.Decrypt(ScopeConnection, tt.value)
			ie := asIpcErr(t, err)
			if ie.Code != "E_SECRET_STORE" || !strings.Contains(ie.Message, "couldn’t be decrypted") {
				t.Errorf("Decrypt(%s) error = %+v, want the decrypt-failure sentence", tt.name, ie)
			}
		})
	}
}

func TestScopeBindsCiphertextToItsKind(t *testing.T) {
	c := availableCipher(t)
	scopes := []Scope{ScopeConnection, ScopeVariable, ScopeVariableHistory}

	for _, sealScope := range scopes {
		enc, err := c.Encrypt(sealScope, "s3cr3t")
		if err != nil {
			t.Fatalf("Encrypt(%s): %v", sealScope, err)
		}
		for _, openScope := range scopes {
			t.Run(string(sealScope)+"->"+string(openScope), func(t *testing.T) {
				got, err := c.Decrypt(openScope, enc)
				if sealScope == openScope {
					if err != nil || got != "s3cr3t" {
						t.Fatalf("Decrypt(%s) on a %s-sealed envelope = (%q, %v), want (%q, nil)", openScope, sealScope, got, err, "s3cr3t")
					}
					return
				}
				if err == nil {
					t.Fatalf("Decrypt(%s) on a %s-sealed envelope succeeded with %q, want a refusal", openScope, sealScope, got)
				}
				ie := asIpcErr(t, err)
				if ie.Code != "E_SECRET_STORE" || !strings.Contains(ie.Message, "couldn’t be decrypted") {
					t.Fatalf("Decrypt(%s) on a %s-sealed envelope error = %+v, want the decrypt-failure sentence", openScope, sealScope, ie)
				}
			})
		}
	}
}

// TestDecryptRefusesAnOlderEnvelopeEvenWithTheRightKey checks "no dual-read path": a kira:v3:
// envelope downgraded to kira:v2: or kira:v1: fails at the prefix check, before key work.
func TestDecryptRefusesAnOlderEnvelopeEvenWithTheRightKey(t *testing.T) {
	c := availableCipher(t)
	enc, err := c.Encrypt(ScopeConnection, "hunter2")
	if err != nil {
		t.Fatalf("Encrypt: %v", err)
	}
	body := enc[len(envelopePrefix):]

	for _, oldPrefix := range []string{"kira:v2:", "kira:v1:"} {
		t.Run(oldPrefix, func(t *testing.T) {
			downgraded := oldPrefix + body
			_, err := c.Decrypt(ScopeConnection, downgraded)
			ie := asIpcErr(t, err)
			if ie.Code != "E_SECRET_STORE" {
				t.Fatalf("Decrypt(%s) code = %s, want E_SECRET_STORE", oldPrefix, ie.Code)
			}
			if !strings.Contains(ie.Message, "must be entered again") {
				t.Errorf("Decrypt(%s) message = %q, want D6's wrong-envelope sentence", oldPrefix, ie.Message)
			}
		})
	}
}

// TestAnUnknownScopeIsRefusedByBothDirections: an unrecognised scope (an untyped constant converts
// to Scope implicitly) is refused by Encrypt, which produces no envelope, and by Decrypt.
func TestAnUnknownScopeIsRefusedByBothDirections(t *testing.T) {
	c := availableCipher(t)
	bad := []Scope{Scope("connections"), Scope("")}

	for _, scope := range bad {
		t.Run(string(scope), func(t *testing.T) {
			enc, err := c.Encrypt(scope, "s3cr3t")
			if err == nil {
				t.Fatalf("Encrypt(%q) succeeded with %q, want a refusal", scope, enc)
			}
			if enc != "" {
				t.Errorf("Encrypt(%q) envelope = %q, want empty on refusal", scope, enc)
			}
			ie := asIpcErr(t, err)
			if ie.Code != "E_CONTRACT" {
				t.Errorf("Encrypt(%q) code = %s, want E_CONTRACT", scope, ie.Code)
			}

			enc2, err := c.Encrypt(ScopeConnection, "s3cr3t")
			if err != nil {
				t.Fatalf("Encrypt(ScopeConnection) to build a fixture: %v", err)
			}
			_, err = c.Decrypt(scope, enc2)
			if err == nil {
				t.Fatalf("Decrypt(%q) succeeded, want a refusal", scope)
			}
			ie2 := asIpcErr(t, err)
			if ie2.Code != "E_CONTRACT" {
				t.Errorf("Decrypt(%q) code = %s, want E_CONTRACT", scope, ie2.Code)
			}
		})
	}
}

// TestScopeStringsAndEnvelopePrefixAreFrozen guards the storage format: each literal is
// load-bearing for secrets already on disk, so a rename must be a deliberate diff.
func TestScopeStringsAndEnvelopePrefixAreFrozen(t *testing.T) {
	if envelopePrefix != "kira:v3:" {
		t.Errorf("envelopePrefix = %q, want %q", envelopePrefix, "kira:v3:")
	}
	if ScopeConnection != "connection" {
		t.Errorf("ScopeConnection = %q, want %q", ScopeConnection, "connection")
	}
	if ScopeVariable != "variable" {
		t.Errorf("ScopeVariable = %q, want %q", ScopeVariable, "variable")
	}
	if ScopeVariableHistory != "variable-history" {
		t.Errorf("ScopeVariableHistory = %q, want %q", ScopeVariableHistory, "variable-history")
	}
	if ScopeMaskKey != "mask-key" {
		t.Errorf("ScopeMaskKey = %q, want %q", ScopeMaskKey, "mask-key")
	}
	if ScopeConnectionURI != "connection-uri" {
		t.Errorf("ScopeConnectionURI = %q, want %q", ScopeConnectionURI, "connection-uri")
	}
	if ScopeScriptParam != "script-param" {
		t.Errorf("ScopeScriptParam = %q, want %q", ScopeScriptParam, "script-param")
	}
	if ScopeAgentCredential != "agent-credential" {
		t.Errorf("ScopeAgentCredential = %q, want %q", ScopeAgentCredential, "agent-credential")
	}
	if ScopeRunMask != "run-mask" {
		t.Errorf("ScopeRunMask = %q, want %q", ScopeRunMask, "run-mask")
	}
}
