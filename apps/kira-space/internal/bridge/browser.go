package bridge

// Browser is the OS-browser seam GitHostService.OpenChangeRequestURL needs.
type Browser interface {
	OpenURL(url string) error
}
