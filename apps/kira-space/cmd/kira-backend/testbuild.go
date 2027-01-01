//go:build !kiratest

package main

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

// testBuild is what a test build changes in the app: nothing in this one.
type testBuild struct{}

func newTestBuild(*sidecar.Server) testBuild     { return testBuild{} }
func (testBuild) options(*appwire.Options) error { return nil }
func (testBuild) wire(*appwire.Wired)            {}
func (testBuild) shell(*appwire.ShellHooks)      {}
func (testBuild) services(bound []any) []any     { return bound }
func (testBuild) forward(*sidecar.Bindings)      {}
