package ade

import (
	"io/fs"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// worktreePointerSound reports whether the linked worktree at path points where git put its admin
// dir: `.git` is a plain file naming a real directory directly under <common>/worktrees. A
// sandboxed agent can rewrite the pointer, and Kira's own git in that worktree would then read a
// config the agent wrote.
func worktreePointerSound(common, path string) bool {
	if common == "" {
		return false
	}
	host := fileservice.Host()
	pointer := filepath.Join(path, ".git")
	if info, err := host.Lstat(pointer); err != nil || !info.Mode.IsRegular() || info.Refused != "" {
		return false
	}
	data, _, err := host.Read(pointer, 4096)
	if err != nil {
		return false
	}
	line, _, _ := strings.Cut(string(data), "\n")
	dir, ok := strings.CutPrefix(strings.TrimSpace(line), "gitdir:")
	if !ok {
		return false
	}
	dir = strings.TrimSpace(dir)
	if !filepath.IsAbs(dir) {
		dir = filepath.Join(path, dir)
	}
	dir = filepath.Clean(dir)
	if info, err := host.Lstat(dir); err != nil || !info.Dir || info.Mode&fs.ModeSymlink != 0 || info.Refused != "" {
		return false
	}
	parent := filepath.Dir(dir)
	return parent == filepath.Join(common, "worktrees") || parent == filepath.Join(evalDir(common), "worktrees")
}
