// Package seedhome_test writes one old home. It is copied into a throwaway tree of a released tag
// and runs there, so it uses only what every tag since v0.3.40 has.
package seedhome_test

import (
	"os"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

func TestMain(m *testing.M) { os.Exit(flowharness.Main(m)) }
