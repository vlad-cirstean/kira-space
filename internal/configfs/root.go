package configfs

import "path/filepath"

// RootName is the config subfolder of an app home; it can later be a git repo.
const RootName = "config"

func Root(home string) string { return filepath.Join(home, RootName) }

func ModuleDir(home, module string) string { return filepath.Join(Root(home), module) }
