//go:build !(darwin && cgo)

package imageclip

import "errors"

// Windows: one clipboard block per format, so one image; several only as a CF_HDROP file list.
// Linux: one payload per MIME target.

// MultiImage reports false: no platform here holds several images.
func (c *Clipboard) MultiImage() bool { return false }

// WriteImages is unsupported here.
func (c *Clipboard) WriteImages([]string) error { return errors.ErrUnsupported }
