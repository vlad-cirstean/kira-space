package termflow_test

import (
	"context"
	"encoding/base64"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/livework"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"regexp"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appevent"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func open(t *testing.T, app *wireapp.App, window, id, cwd string) {
	t.Helper()
	if _, err := app.W.Terminal.Open(terminal.OpenArgs{TerminalID: id, WindowKey: window, Cwd: cwd, Cols: 80, Rows: 24}); err != nil {
		t.Fatal(err)
	}
}

// out returns one terminal's decoded output and exit recorded since mark, for window.
func out(t *testing.T, app *wireapp.App, mark int, window, id string) (text string, exited bool, code int) {
	var sb strings.Builder
	for _, ev := range app.Events.Since(mark, appevent.ChannelTerminal) {
		var te terminal.Event
		ev.Decode(t, &te)
		if te.TerminalID != id || ev.Window != window {
			continue
		}
		if te.Data != "" {
			raw, _ := base64.StdEncoding.DecodeString(te.Data)
			sb.Write(raw)
		}
		if te.Exited {
			exited = true
			if te.ExitCode != nil {
				code = *te.ExitCode
			}
		}
	}
	return sb.String(), exited, code
}

// waitMatch waits until the terminal's output matches re and returns the first submatch set.
func waitMatch(t *testing.T, app *wireapp.App, mark int, window, id string, re *regexp.Regexp) []string {
	t.Helper()
	var m []string
	testx.WaitUntil(t, wait, func() bool {
		text, _, _ := out(t, app, mark, window, id)
		m = re.FindStringSubmatch(text)
		return m != nil
	})
	return m
}

func waitExit(t *testing.T, app *wireapp.App, mark int, window, id string) int {
	t.Helper()
	var code int
	testx.WaitUntil(t, wait, func() bool {
		var exited bool
		_, exited, code = out(t, app, mark, window, id)
		return exited
	})
	return code
}

func write(t *testing.T, app *wireapp.App, id, text string) {
	t.Helper()
	if err := app.W.Terminal.Write(terminal.WriteArgs{TerminalID: id, Data: base64.StdEncoding.EncodeToString([]byte(text))}); err != nil {
		t.Fatal(err)
	}
}

// line matches a whole output line (a pty may lead it with a bare CR), so the typed command's echo
// is no match.
func line(s string) *regexp.Regexp {
	return regexp.MustCompile(`(?m)(?:^|\r)` + regexp.QuoteMeta(s) + `\r?$`)
}

func plainText(parts []scripts.Part) string {
	var sb strings.Builder
	for _, p := range parts {
		if p.Var != "" {
			sb.WriteString(p.Value)
		} else {
			sb.WriteString(p.Text)
		}
	}
	return sb.String()
}

// scriptReport is the text the app appends to every headless smart prompt.
func scriptReport() string {
	return llmprompts.HeadlessScriptReportSuffix.Text(llmprompts.Defaults(), llmprompts.NoVars{})
}

func held(t *testing.T, app *wireapp.App) []livework.Item {
	t.Helper()
	got, err := app.Test.RunnerHeld(context.Background(), testseam.RunnerHeldArgs{})
	if err != nil {
		t.Fatalf("RunnerHeld: %v", err)
	}
	return got.Items
}

// session is what the backend's terminal registry holds of one terminal.
func session(t *testing.T, app *wireapp.App, id string) testseam.TerminalResult {
	t.Helper()
	got, err := app.Test.Terminal(context.Background(), testseam.TerminalArgs{TerminalID: id})
	if err != nil {
		t.Fatalf("Terminal: %v", err)
	}
	return got
}

// quitStoppingAll quits the app answering the quit prompt with Stop all.
func quitStoppingAll(t *testing.T, app *wireapp.App) {
	t.Helper()
	app.RequestQuit(t)
	testx.WaitUntil(t, wait, func() bool {
		st, err := app.W.Lifecycle.QuitStatus()
		return err == nil && st.Asking
	})
	if err := app.W.Lifecycle.ConfirmQuit(bridge.LifecycleConfirmQuitArgs{Work: bridge.QuitWorkStop}); err != nil {
		t.Fatal(err)
	}
	app.WaitExit(t)
}
