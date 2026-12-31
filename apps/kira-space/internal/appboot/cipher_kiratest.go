//go:build kiratest

package appboot

import (
	"fmt"
	"os"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam/testdoc"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// NewCipher in the test-only build (`-tags kiratest`): skips the OS keychain so a sidecar boots
// on a temp home; the options document can make it unavailable. Refuses to run unless
// KIRA_TEST_SIDECAR=1.
func NewCipher() *secrets.Cipher {
	if os.Getenv("KIRA_TEST_SIDECAR") != "1" {
		fmt.Fprintln(os.Stderr, "kira: this is a kiratest build with an insecure cipher; set KIRA_TEST_SIDECAR=1 to run it")
		os.Exit(2)
	}
	fmt.Fprintln(os.Stderr, "kira: WARNING kiratest build: credentials are NOT protected (hardcoded key, no keychain)")
	doc, _ := testdoc.Load()
	return secrets.NewInsecure(doc == nil || doc.Secrets != testopts.SecretsUnavailable)
}
