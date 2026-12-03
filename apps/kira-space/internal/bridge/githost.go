package bridge

import (
	"context"
	"net/url"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// GitHostService opens a change request in the OS browser, since a bare `<a href>` would navigate the app
// window. The renderer names it by number, gitrpc composes the URL, and this service re-validates scheme,
// host and path before Browser.OpenURL: both sides of the boundary check.
type GitHostService struct {
	Deps    appcore.Deps
	Browser Browser
}

// OpenChangeRequestURLArgs is OpenChangeRequestURL's own request.
type OpenChangeRequestURLArgs struct {
	URL string `json:"url"`
}

// OpenChangeRequestURL opens args.URL in the OS browser, refusing anything that no registered
// provider accepts as a change-request URL — BrowserManager.OpenURL (pkg/application) validates
// nothing at all, and macOS `open` will act on any scheme it recognises.
func (s *GitHostService) OpenChangeRequestURL(args OpenChangeRequestURLArgs) error {
	var hosts *githost.Registry
	if s.Deps.GitRegistry != nil {
		hosts = s.Deps.GitRegistry.Hosts.Registry
	}
	u, err := url.Parse(args.URL)
	if err != nil || !hosts.IsChangeRequestURL(context.Background(), u) {
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.space.gitHost.notChangeRequestUrl.body",
			map[string]string{"changeRequests": hosts.ChangeRequestLabels()})
	}
	return ipcerr.InternalErr(s.Browser.OpenURL(args.URL))
}

// Providers lists every registered code host provider, for naming it in the UI.
func (s *GitHostService) Providers() githost.Providers {
	var hosts *githost.Registry
	if s.Deps.GitRegistry != nil {
		hosts = s.Deps.GitRegistry.Hosts.Registry
	}
	return githost.Providers{Providers: hosts.Infos()}
}

// Tools probes every code host CLI, concurrently, and returns each with its setup steps. Refresh
// bypasses the cached probes.
func (s *GitHostService) Tools(ctx context.Context, args ToolsArgs) (ToolsResult, error) {
	var hosts *githost.Registry
	if s.Deps.GitRegistry != nil {
		hosts = s.Deps.GitRegistry.Hosts.Registry
	}
	var tools []Tool
	var probes []func()
	for _, p := range hosts.All() {
		cs, ok := p.(githost.CLISetup)
		if !ok {
			continue
		}
		t := p.Terms()
		i := len(tools)
		tools = append(tools, Tool{Kind: ToolKindHost, Provider: p.ID(), Label: t.Label, CLI: t.CLI, Setup: cs.Setup()})
		probes = append(probes, func() {
			st := cs.CLIStatus(ctx, args.Refresh)
			tools[i].Status = ToolStatus{
				Kind: st.Kind, Path: st.Path, Version: st.Version, Account: st.Account, Site: st.Site, Reason: st.Reason, Probed: nonNil(st.Probed),
			}
		})
	}
	var g errgroup.Group
	for _, probe := range probes {
		g.Go(func() error { probe(); return nil })
	}
	_ = g.Wait() // a probe reports failure in its Status
	if tools == nil {
		tools = []Tool{}
	}
	return ToolsResult{Tools: tools}, nil
}

func nonNil(s []string) []string {
	if s == nil {
		return []string{}
	}
	return s
}
