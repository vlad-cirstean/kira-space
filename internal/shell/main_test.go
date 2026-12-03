package shell_test

import (
	"os"
	"testing"

	"github.com/wailsapp/wails/v3/pkg/application"
)

// testApp is the one *application.App every test file shares: application.New short-circuits on a
// non-nil globalApplication, so a test binary gets one App. Tests use distinct event names or
// unsubscribe, and never call Run().
var testApp *application.App

func TestMain(m *testing.M) {
	testApp = application.New(application.Options{Name: "Shell Test"})
	os.Exit(m.Run())
}
