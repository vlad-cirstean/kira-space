package bridge

import "github.com/kirathecat/kira-studio/internal/shell"

// LinkService opens a URL in the OS browser for `link.openExternal`, checking shape only:
// well-formed http(s), never `javascript:` or `file:`.
type LinkService struct {
	Browser Browser
}

// LinkOpenExternalArgs is OpenExternal's own request.
type LinkOpenExternalArgs struct {
	URL string `json:"url"`
}

// OpenExternal opens args.URL in the OS browser, refusing anything but a well-formed http(s) URL
// with a host.
func (s *LinkService) OpenExternal(args LinkOpenExternalArgs) error {
	return shell.OpenExternalURL(s.Browser, args.URL)
}
