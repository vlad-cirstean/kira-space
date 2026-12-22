// Package frontend embeds the built phone app both composition roots serve.
package frontend

import (
	"embed"
	"io/fs"
)

//go:embed all:dist-mobile
var distMobile embed.FS

// MobileAssets is the built phone app's file system.
func MobileAssets() fs.FS {
	sub, err := fs.Sub(distMobile, "dist-mobile")
	if err != nil {
		panic(err) // constant embed path: only a build-time mistake fails here
	}
	return sub
}
