//go:build kiratest

package main

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam/testbackend"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam/testdoc"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

// testBuild applies the options document and adds the test calls.
type testBuild struct{ backend *testbackend.Backend }

func newTestBuild(server *sidecar.Server) testBuild {
	// appboot read it already and ended the process on a bad one.
	doc, _ := testdoc.Load()
	return testBuild{testbackend.New(doc, server)}
}

func (t testBuild) options(o *appwire.Options) error { return t.backend.Options(o) }
func (t testBuild) wire(w *appwire.Wired)            { t.backend.Wire(w) }
func (t testBuild) shell(h *appwire.ShellHooks)      { t.backend.Shell(h) }
func (t testBuild) services(bound []any) []any       { return append(bound, t.backend.Service()) }
func (t testBuild) forward(b *sidecar.Bindings)      { t.backend.Forward(b) }
