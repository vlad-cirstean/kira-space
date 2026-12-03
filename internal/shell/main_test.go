package shell_test

import (
	"os"
	"testing"

	"github.com/wailsapp/wails/v3/pkg/application"
)

// testApp is the one *application.App all tests share: application.New short-circuits on a non-nil
// globalApplication. Use distinct event names or unsubscribe; never call Run().
var testApp *application.App

func TestMain(m *testing.M) {
	testApp = application.New(application.Options{Name: "Shell Test"})
	os.Exit(m.Run())
}
