// mkdmg wraps a .app into the styled installer disk image. The library's own CLI cannot set icon
// positions.
package main

import (
	"flag"
	"fmt"
	"os"
	"path/filepath"

	"github.com/leaanthony/dmg/dmg"
)

func main() {
	app := flag.String("app", "", "the .app bundle to put on the image")
	out := flag.String("out", "", "the .dmg to write")
	assets := flag.String("assets", "apps/kira-space/build/darwin", "directory with dmg-background.png and icons.icns")
	flag.Parse()
	if *app == "" || *out == "" {
		flag.Usage()
		os.Exit(2)
	}
	if err := build(*app, *out, *assets); err != nil {
		fmt.Fprintln(os.Stderr, "mkdmg:", err)
		os.Exit(1)
	}
}

func build(app, out, assets string) error {
	name := filepath.Base(app)
	icon := filepath.Join(assets, "icons.icns")
	opts := dmg.DefaultOptions(app, out)
	opts.VolumeName = name[:len(name)-len(filepath.Ext(name))]
	opts.Window = dmg.WindowConfig{X: 100, Y: 100, Width: 540, Height: 380}
	opts.Icon = dmg.IconConfig{Size: 96, TextSize: 12, GridSpace: 100}
	opts.Files[name] = app
	// Finder measures from under the title bar, so the row sits above the window's middle.
	opts.IconPositions = map[string]dmg.IconPosition{
		name:           {X: 151, Y: 164},
		"Applications": {X: 388, Y: 164},
	}
	opts.Background = &dmg.BackgroundConfig{File: filepath.Join(assets, "dmg-background.png")}
	opts.VolumeIcon = icon
	opts.FileIcon = icon
	return dmg.Build(opts)
}
