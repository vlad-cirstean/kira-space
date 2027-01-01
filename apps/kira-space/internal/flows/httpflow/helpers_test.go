package httpflow

import (
	"bytes"
	"context"
	"errors"
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/httpclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

var (
	ctx = context.Background()
)

func newOp() string { return ids.NewID() }

// get builds a GET send on the scratch tab.
func get(url string) bridge.HttpSendArgs {
	return bridge.HttpSendArgs{OpID: newOp(), TabID: "tab-1", Method: "GET", URL: url}
}

func send(t *testing.T, app *wireapp.App, args bridge.HttpSendArgs) httpclient.Response {
	t.Helper()
	res, err := app.W.Http.Send(ctx, args)
	if err != nil {
		t.Fatalf("Send %s %s: %v", args.Method, args.URL, err)
	}
	return res
}

func sendErr(t *testing.T, app *wireapp.App, args bridge.HttpSendArgs) *ipcerr.Error {
	t.Helper()
	_, err := app.W.Http.Send(ctx, args)
	if err == nil {
		t.Fatalf("Send %s %s: want an error, got none", args.Method, args.URL)
	}
	var ie *ipcerr.Error
	if !errors.As(err, &ie) {
		t.Fatalf("Send error %T is not an ipcerr.Error: %v", err, err)
	}
	return ie
}

func setApi(t *testing.T, app *wireapp.App, patch model.ApiPatch) {
	t.Helper()
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{Api: &patch}}); err != nil {
		t.Fatalf("Settings.Set: %v", err)
	}
}

func mustNotContain(t *testing.T, what, haystack, needle string) {
	t.Helper()
	if bytes.Contains([]byte(haystack), []byte(needle)) {
		t.Errorf("%s contains %q", what, needle)
	}
}

func writeFile(t *testing.T, name string, data []byte) string {
	t.Helper()
	p := filepath.Join(t.TempDir(), name)
	if err := os.WriteFile(p, data, 0o600); err != nil {
		t.Fatal(err)
	}
	return p
}

type flowharnessRequest = rig.Request

type errBox struct{ err error }

func ipcCode(err error) string {
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return ie.Code
	}
	return ""
}
