package grpcclient

import (
	"context"
	"path/filepath"

	"github.com/bufbuild/protocompile"
	"google.golang.org/protobuf/reflect/protoregistry"
)

// resolveProto compiles a supplied .proto and its import paths with protocompile; no protoc, as this app ships as
// a signed sandboxed .app with no toolchain.
func resolveProto(ctx context.Context, src Source) (*resolved, error) {
	if src.ProtoPath == "" {
		return nil, BadRequest("a .proto file is required")
	}

	ctx, cancel := context.WithTimeout(ctx, defaultReflectionTimeout)
	defer cancel()

	// Import paths default to the file's own directory, which always goes first so its basename resolves.
	dir := filepath.Dir(src.ProtoPath)
	paths := []string{dir}
	for _, p := range src.ImportPaths {
		if p != "" && p != dir {
			paths = append(paths, p)
		}
	}
	base := filepath.Base(src.ProtoPath)

	compiler := protocompile.Compiler{
		Resolver: protocompile.WithStandardImports(&protocompile.SourceResolver{ImportPaths: paths}),
	}
	files, err := compiler.Compile(ctx, base)
	if err != nil {
		// protocompile's own "file:line:col: message" error, first one not a cascade, passes through verbatim.
		return nil, SchemaError(err.Error())
	}

	reg := new(protoregistry.Files)
	for _, f := range files {
		if err := registerTransitive(reg, f); err != nil {
			return nil, err
		}
	}
	return &resolved{files: reg, mode: string(SourceProto)}, nil
}
