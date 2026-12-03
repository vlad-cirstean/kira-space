package bridge

import "github.com/kirathecat/kira-studio/internal/shell"

// LinkService opens a URL in the OS browser for git-ui's `link.openExternal` handler. The URL is already
// untrusted renderer content, so it validates shape only: well-formed http(s), never `javascript:` or
// `file:`.
type LinkService struct {
	Browser Browser
}

// LinkOpenExternalArgs is OpenExternal's own request.
type LinkOpenExternalArgs struct {
	URL string `json:"url"`
}

// OpenExternal opens args.URL in the OS browser, refusing anything that is not a well-formed
// http(s) URL with a non-empty host.
func (s *LinkService) OpenExternal(args LinkOpenExternalArgs) error {
	return shell.OpenExternalURL(s.Browser, args.URL)
}
