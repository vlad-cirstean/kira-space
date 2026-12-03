// Package github wraps the user's `gh` CLI, spawned argv-only like gitclient spawns `git` but through its
// own Runner/Discovery/Client (gitclient.Runner adds git-only `-c` overrides and `--no-pager`, which `gh`
// rejects). It shares discovery seams via cliprobe.
//
// It owns no credential: it never sets, reads or logs GH_TOKEN or GITHUB_TOKEN (runner.go's ghHygieneEnv
// holds neither); every call rides the machine's `gh auth` state.
//
// Differences from git: probe order is PATH, /opt/homebrew/bin/gh, /usr/local/bin/gh with no CLT-shim gate;
// `gh` is optional with no path setting, so an inert feature is the failure mode; no version floor, as
// every call used is stable since 1.0. Tests drive fake Locator/Runner/Clock, so no real `gh` is needed.
package github
