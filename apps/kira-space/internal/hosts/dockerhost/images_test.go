package dockerhost

import (
	"context"
	"io"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
)

// fakeEngine keeps a set of tags; Build adds one and records it.
type fakeEngine struct {
	have   map[string]bool
	builds []string
}

func (f *fakeEngine) HasImage(_ context.Context, ref string) (bool, error) { return f.have[ref], nil }
func (f *fakeEngine) Pull(_ context.Context, ref string, _ io.Writer) error {
	f.have[ref] = true
	return nil
}
func (f *fakeEngine) Build(_ context.Context, _, tag string, _ io.Writer) error {
	f.have[tag] = true
	f.builds = append(f.builds, tag)
	return nil
}

func ensure(t *testing.T, f *fakeEngine, spec hosts.ImageSpec) Image {
	t.Helper()
	img, err := (&Builder{Engine: f}).Ensure(context.Background(), spec, io.Discard)
	if err != nil {
		t.Fatal(err)
	}
	return img
}

// Layer cache: the same spec builds nothing twice, a new script rebuilds layers 2 and 3 only, a new
// base rebuilds all three, and no script skips layer 2.
func TestEnsureRebuildsOnlyChangedLayers(t *testing.T) {
	f := &fakeEngine{have: map[string]bool{"img:1": true, "img:2": true}}
	spec := hosts.ImageSpec{Kind: hosts.ImageCustom, Base: "img:1", SetupScript: "apt-get install -y git"}
	first := ensure(t, f, spec)
	if len(first.Layers) != 3 || len(f.builds) != 2 {
		t.Fatalf("first: layers %d, builds %v; want 3 layers and setup+user built", len(first.Layers), f.builds)
	}
	f.builds = nil
	if again := ensure(t, f, spec); again.Ref != first.Ref || len(f.builds) != 0 {
		t.Fatalf("same spec rebuilt %v", f.builds)
	}
	spec.SetupScript = "apt-get install -y git curl"
	changed := ensure(t, f, spec)
	if changed.Ref == first.Ref || len(f.builds) != 2 || changed.Layers[0].Built {
		t.Fatalf("new script: builds %v, base built %v", f.builds, changed.Layers[0].Built)
	}
	f.builds = nil
	spec.Base = "img:2"
	if ensure(t, f, spec); len(f.builds) != 2 {
		t.Fatalf("new base: builds %v, want setup and user", f.builds)
	}
	f.builds = nil
	bare := ensure(t, f, hosts.ImageSpec{Kind: hosts.ImageCustom, Base: "img:1"})
	if len(bare.Layers) != 2 || !slices.Equal(f.builds, []string{bare.Ref}) {
		t.Fatalf("no script: layers %d, builds %v", len(bare.Layers), f.builds)
	}
}

// The example Dockerfile the user copies extends the exact kira-dev tag Kira builds.
func TestExampleExtendsCurrentBase(t *testing.T) {
	if want := "FROM " + KiraDevRef(); !strings.Contains(ExampleDockerfile(), want) {
		t.Fatalf("example does not contain %q:\n%s", want, ExampleDockerfile())
	}
}
