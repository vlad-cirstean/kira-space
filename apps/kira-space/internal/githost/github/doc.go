// Package github wraps the user's `gh` CLI, spawned argv-only through its own
// Runner/Discovery/Client; gitclient.Runner's git-only `-c` overrides and `--no-pager` break `gh`.
// It owns no credential: it never sets, reads or logs GH_TOKEN or GITHUB_TOKEN; calls ride the
// machine's `gh auth` state.
// Probe order is PATH, /opt/homebrew/bin/gh, /usr/local/bin/gh with no CLT-shim gate; `gh` is
// optional, so an inert feature is the failure mode; no version floor.
// Tests drive fake Locator/Runner/Clock.
package github
