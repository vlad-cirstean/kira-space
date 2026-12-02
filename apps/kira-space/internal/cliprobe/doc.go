// Package cliprobe holds the shared seams of CLI discovery for git, gh and az: locate the binary,
// run one bounded probe step, cache the verdict with a TTL. Spawning and classification stay with
// each CLI's package. Nothing here spawns a process or reads an env var, file or token.
package cliprobe
