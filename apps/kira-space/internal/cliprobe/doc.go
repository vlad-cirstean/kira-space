// Package cliprobe holds the shared seams of CLI discovery for git, gh and az: locate the binary, run one bounded probe step, cache the
// verdict with a TTL. Spawning and classification stay with each CLI's package; nothing here spawns a process or reads env, file or token.
package cliprobe
