# Terminal (Rust)

`kira-svc-terminal`, plus `kira_svc_runner::session` for a child on a runner. No program links it yet. Seam:
`backend::Backend`. The crates start no task or thread: each long job is a future the caller drives.

- End order (`session`): pump returns, session is over, end hook (skipped when detached), last output with the exit,
  out of the registry, done.
- Lock order: registry, then the terminal's hold. A terminal's events are sent under its hold lock, so a release and
  the next batch cannot swap. No lock spans an await.
- `local::LocalPty::spawn`: on Linux the child dies with the starting thread. Call it on a thread that outlives the
  terminal, never from a blocking pool.
- Hold: a terminal moving between windows keeps its newest 1 MiB; the adopter is told when older output was dropped.
  `end` counts all bytes, dropped ones included.
- Runner session: an output record counts as read only after `on_data` returned. A quit detaches without ending the
  child; the session row stays for the next attach.
