// Package gitpath is the git module's single Unicode-canonicalisation point, shared by gitclient,
// gitclient/porcelain, gitrpc and gitreview without inverting the layering.
// Tier 1, absolute/directory paths (RepoID, Root, GitDir, CommonDir, worktree dirs, filesystem-event paths,
// client-supplied directories): NFC-normalized at ingestion. They only serve as keys, comparands, chdir targets
// or Stat operands, and APFS/HFS+ access is normalization-insensitive.
// Tier 2, repository-relative file paths (porcelain status/diff-tree/diff/stash-show output): never normalized.
// They go back to git as pathspecs or <rev>:<path> operands compared bytewise, so an NFC spelling of an NFD entry
// fails with `fatal: path 'café.txt' does not exist in 'HEAD'`. Never call this package on one.
package gitpath

import (
	"path/filepath"

	"golang.org/x/text/unicode/norm"
)

// NFC returns p in Unicode Normalization Form C, for absolute/directory paths only.
// Unguarded on purpose: NFC on NFC input costs 46.5ns/0 allocs; an IsNormalString guard costs 58.7ns/1 alloc.
func NFC(p string) string { return norm.NFC.String(p) }

// CleanNFC is filepath.Clean composed with NFC, the form every absolute path in this module is stored and compared in.
// The two commute (NFC creates and destroys no "/"); the fixed order keeps call sites and goldens deterministic.
func CleanNFC(p string) string { return NFC(filepath.Clean(p)) }
