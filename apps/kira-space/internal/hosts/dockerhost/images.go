// Package dockerhost builds and runs the container behind a Docker host: the layered image, then
// (Part 11) the container, runner copy-in and exec transport.
package dockerhost

import (
	"context"
	"crypto/sha256"
	"embed"
	"encoding/hex"
	"fmt"
	"io"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

//go:embed images/*
var imageFiles embed.FS

// Tag repositories of the three layers.
const (
	repoDev   = "kira-dev"
	repoSetup = "kira-host-setup"
	repoHost  = "kira-host"
)

// Engine is what the build needs from Docker: the CLI in production, a fake in tests.
type Engine interface {
	// HasImage reports whether ref exists locally.
	HasImage(ctx context.Context, ref string) (bool, error)
	// Pull fetches ref, writing progress to log.
	Pull(ctx context.Context, ref string, log io.Writer) error
	// Build runs `docker build` on a context dir holding a Dockerfile, tags it, logs progress.
	Build(ctx context.Context, dir, tag string, log io.Writer) error
}

// Layer is one step of the image chain.
type Layer struct {
	Name  string // "base", "setup", "user"
	Ref   string
	Built bool // false: the tag was already there
}

// Image is the finished chain; Ref is what the container runs.
type Image struct {
	Ref    string
	Layers []Layer
}

// Builder turns an image spec into the three cached layers. Each layer is tagged by a hash of its
// inputs and built only when its tag is missing: a new script rebuilds layers 2 and 3, a new base
// rebuilds all three. The chain is a list, so a later chapter can append a per-repo layer.
type Builder struct {
	Engine Engine
}

func shortHash(parts ...string) string {
	h := sha256.New()
	for _, p := range parts {
		fmt.Fprintf(h, "%d:%s", len(p), p)
	}
	return hex.EncodeToString(h.Sum(nil))[:12]
}

func mustFile(name string) string {
	b, err := imageFiles.ReadFile("images/" + name)
	if err != nil {
		panic(err) // embedded at build time
	}
	return string(b)
}

// KiraDevRef is the tag of the shipped base image; it changes with the Dockerfile text.
func KiraDevRef() string { return repoDev + ":" + shortHash(mustFile("kira-dev.Dockerfile")) }

// ExampleDockerfile is the text Settings shows for users extending kira-dev with `FROM`.
func ExampleDockerfile() string {
	return strings.ReplaceAll(mustFile("example.Dockerfile"), "@TAG@", strings.TrimPrefix(KiraDevRef(), repoDev+":"))
}

// Ensure builds whatever layer is missing and returns the chain. log gets every step.
func (b *Builder) Ensure(ctx context.Context, spec hosts.ImageSpec, log io.Writer) (Image, error) {
	if err := spec.Check(); err != nil {
		return Image{}, err
	}
	base, err := b.base(ctx, spec, log)
	if err != nil {
		return Image{}, err
	}
	layers := []Layer{base}
	ref := base.Ref
	if strings.TrimSpace(spec.SetupScript) != "" {
		setup, err := b.layer(ctx, "setup", repoSetup+":"+shortHash(ref, spec.SetupScript), log, map[string]string{
			"Dockerfile": "FROM " + ref + "\nUSER root\nCOPY setup.sh /tmp/kira-setup.sh\nRUN sh -e /tmp/kira-setup.sh && rm -f /tmp/kira-setup.sh\n",
			"setup.sh":   spec.SetupScript,
		})
		if err != nil {
			return Image{}, err
		}
		layers, ref = append(layers, setup), setup.Ref
	}
	tmpl := mustFile("user.Dockerfile")
	user, err := b.layer(ctx, "user", repoHost+":"+shortHash(ref, tmpl), log, map[string]string{
		"Dockerfile": strings.ReplaceAll(tmpl, "@BASE@", ref),
	})
	if err != nil {
		return Image{}, err
	}
	return Image{Ref: user.Ref, Layers: append(layers, user)}, nil
}

func (b *Builder) base(ctx context.Context, spec hosts.ImageSpec, log io.Writer) (Layer, error) {
	if spec.Kind == hosts.ImageCustom {
		ok, err := b.Engine.HasImage(ctx, spec.Base)
		if err != nil {
			return Layer{}, err
		}
		if !ok {
			fmt.Fprintf(log, "== base: pulling %s\n", spec.Base)
			if err := b.Engine.Pull(ctx, spec.Base, log); err != nil {
				return Layer{}, err
			}
		}
		return Layer{Name: "base", Ref: spec.Base, Built: !ok}, nil
	}
	return b.layer(ctx, "base", KiraDevRef(), log, map[string]string{"Dockerfile": mustFile("kira-dev.Dockerfile")})
}

// layer builds ref from the given context files unless the tag exists.
func (b *Builder) layer(ctx context.Context, name, ref string, log io.Writer, files map[string]string) (Layer, error) {
	ok, err := b.Engine.HasImage(ctx, ref)
	if err != nil {
		return Layer{}, err
	}
	if ok {
		fmt.Fprintf(log, "== %s: %s cached\n", name, ref)
		return Layer{Name: name, Ref: ref}, nil
	}
	fmt.Fprintf(log, "== %s: building %s\n", name, ref)
	dir, cleanup, err := fileservice.Host().TempDir("", "kira-host-build-")
	if err != nil {
		return Layer{}, err
	}
	defer cleanup()
	for n, content := range files {
		if _, err := fileservice.Host().Write(filepath.Join(dir, n), []byte(content), fileservice.WriteOptions{Perm: 0o600}); err != nil {
			return Layer{}, err
		}
	}
	if err := b.Engine.Build(ctx, dir, ref, log); err != nil {
		return Layer{}, fmt.Errorf("%s layer: %w", name, err)
	}
	return Layer{Name: name, Ref: ref, Built: true}, nil
}
