package appflow_test

import (
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
)

func TestDateFormatReachesGit(t *testing.T) {
	app := wireapp.New(t)
	gs := app.OpenGitStream()
	if got := gitStatusOf(gs).DateFormat; got != "relative" {
		t.Fatalf("default dateFormat = %q, want relative", got)
	}
	for _, format := range []string{"absolute", "relative"} {
		setSettings(t, app, model.SettingsPatch{Appearance: &model.AppearancePatch{DateFormat: &format}})
		if got := gitStatusOf(gs).DateFormat; got != format {
			t.Fatalf("app.init dateFormat = %q after setting %q", got, format)
		}
	}
	bad := "yesterday"
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{Appearance: &model.AppearancePatch{DateFormat: &bad}}}); err == nil {
		t.Fatal("invalid dateFormat accepted")
	}
	if got := gitStatusOf(gs).DateFormat; got != "relative" {
		t.Fatalf("dateFormat = %q after a refused value, want relative", got)
	}
}

func TestOpenLinks(t *testing.T) {
	app := wireapp.New(t)
	open := func(url string) error { return app.W.Link.OpenExternal(bridge.LinkOpenExternalArgs{URL: url}) }

	if err := open("https://example.com/docs?q=1"); err != nil {
		t.Fatal(err)
	}
	if err := open("http://localhost:3000/"); err != nil {
		t.Fatal(err)
	}
	for _, bad := range []string{"javascript:alert(1)", "file:///etc/passwd", "ftp://example.com/x", "https://", "//example.com", "example.com", ""} {
		if err := open(bad); err == nil {
			t.Errorf("OpenExternal(%q) succeeded", bad)
		}
	}

	pr := func(url string) error {
		return app.W.GitHost.OpenChangeRequestURL(bridge.OpenChangeRequestURLArgs{URL: url})
	}
	if err := pr("https://github.com/acme/api/pull/12"); err != nil {
		t.Fatal(err)
	}
	for _, bad := range []string{
		"http://github.com/acme/api/pull/12", "https://github.com/acme/api/issues/12", "https://github.com/acme/api/pull/x",
		"https://evil.example/acme/api/pull/12", "https://github.com.evil.example/acme/api/pull/12", "javascript:alert(1)",
	} {
		if err := pr(bad); err == nil {
			t.Errorf("OpenChangeRequestURL(%q) succeeded", bad)
		}
	}

	if p, err := app.W.AdeTask.HostProviders(ctx); err != nil || len(p.Providers) != 2 || p.Providers[0].ID != "github" || p.Providers[1].ID != "azure" {
		t.Fatalf("HostProviders = %+v, %v, want github, azure", p, err)
	}
	if p := app.W.GitHost.Providers(); len(p.Providers) != 2 || p.Providers[0].ID != "github" || p.Providers[1].ID != "azure" {
		t.Fatalf("Providers = %+v, want github, azure", p)
	}

	want := []string{"https://example.com/docs?q=1", "http://localhost:3000/", "https://github.com/acme/api/pull/12"}
	if got := app.Browser.Opened(); !slices.Equal(got, want) {
		t.Fatalf("browser opened %v, want only %v", got, want)
	}
}

func TestTerminalLinkOpen(t *testing.T) {
	app := wireapp.New(t)
	const url = "https://github.com/acme/api/pull/7"
	args := bridge.LinkOpenExternalArgs{URL: url}
	app.Contract(t, "terminal-link", "args:LinkService.OpenExternal", args)
	if err := app.W.Link.OpenExternal(args); err != nil {
		t.Fatal(err)
	}
	if err := app.W.Link.OpenExternal(bridge.LinkOpenExternalArgs{URL: "mailto:dev@example.com"}); err == nil {
		t.Error("OpenExternal(mailto) succeeded")
	}
	if got := app.Browser.Opened(); !slices.Equal(got, []string{url}) {
		t.Fatalf("browser opened %v, want only [%s]", got, url)
	}
}
