// Package github is the whole GitHub surface: a Go wrapper around the user's `gh` CLI, spawned as
// internal/gitclient spawns `git` (argv only, no shell) but through its own Runner/Discovery/Client:
// gitclient.Runner prepends git-only `-c` overrides and appends `--no-pager`, which `gh` rejects. It
// shares gitclient's discovery seams through cliprobe (Locator, bounded probe step, TTL cache).
//
// This package owns no credential. It never sets, reads or logs GH_TOKEN or GITHUB_TOKEN: every
// environment variable the Runner appends is named in runner.go's ghHygieneEnv table, which holds
// neither. Whatever `gh auth` state the machine has is what every call rides on, delegating
// entirely to the `gh` CLI (SPEC §3.5).
//
// gh's departures from git:
//   - Probe order: PATH, /opt/homebrew/bin/gh, /usr/local/bin/gh. No Xcode Command Line Tools shim
//     gate: `gh` has no analogue of git's CLT-shim trap.
//   - No configured path: there is no `gh.path` setting, and `gh` is optional, so an inert feature
//     is the designed failure mode. Locate gets "".
//   - No version floor: every `gh api`/`gh auth status` call here is stable since `gh` 1.0, so
//     there is no RequiredVersion/tooOld kind.
//
// `gh` is not installed in the development container: every test drives a fake Locator/Runner/
// Clock, as gitclient/discovery_test.go does for git, so `go test ./...` passes without a real `gh`.
package github
