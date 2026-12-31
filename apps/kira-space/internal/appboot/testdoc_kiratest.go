//go:build kiratest

package appboot

import (
	"fmt"
	"os"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam/testdoc"
)

// checkTestDocument ends the process on a bad options document, before storage opens.
func checkTestDocument() {
	if _, err := testdoc.Load(); err != nil {
		fmt.Fprintf(os.Stderr, "%s: %v\n", testdoc.Env, err)
		os.Exit(2)
	}
}
