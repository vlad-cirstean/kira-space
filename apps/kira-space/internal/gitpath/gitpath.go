// Package gitpath is the git module's single Unicode-canonicalisation point.
// Tier 1, absolute/directory paths (RepoID, Root, GitDir, event paths): NFC-normalized at
// ingestion; they are only keys, comparands or Stat operands.
// Tier 2, repository-relative file paths (status/diff/stash output): never normalized; git compares
// them bytewise, so NFC fails `fatal: path 'café.txt' does not exist in 'HEAD'`.
package gitpath

import (
	"path/filepath"

	"golang.org/x/text/unicode/norm"
)

// NFC returns p in form C, for absolute/directory paths only; unguarded (guard is slower).
func NFC(p string) string { return norm.NFC.String(p) }

// CleanNFC is filepath.Clean composed with NFC, the form of every absolute path here; the two
// commute, and the fixed order keeps goldens deterministic.
func CleanNFC(p string) string { return NFC(filepath.Clean(p)) }
