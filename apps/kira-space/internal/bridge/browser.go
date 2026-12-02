package bridge

// Browser is the OS-browser seam GitHostService.OpenChangeRequestURL needs — each app declares
// its own Browser interface where it is consumed.
type Browser interface {
	OpenURL(url string) error
}
