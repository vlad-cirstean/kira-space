# Terminal (Rust)

`kira-svc-terminal`, plus `kira_svc_runner::session` for a child on a runner. Seam for a child: `backend::Backend`.
Below `TerminalService` the crates start no task or thread: each long job is a future the caller drives.

- `TerminalService` (`service`) drives them: the end of a terminal and its output batch are each a task of the
  service. Output is batched (16 ms, 64 KiB), goes through the hold, and reaches its window as `terminal::Event`.
- `seams`: what else a launch gets (another place to run, agent composing, script runs, an arbiter of input and
  size). Without one the command runs here as sent; a script id or launch token is refused. None is set yet.
- An open reserves its id before anything is recorded, so a window closing meanwhile gets no terminal. A failed
  open undoes the script run, token and composing.
- The service stops before the database and takes at most 6 s to end its terminals. A closed window ends its
  terminals; only agent terminals count as work a quit asks about.
- A moved terminal tab's terminal is re-owned after its rows moved (`kira_svc_tabs::MoveTerminals`). One that
  ended meanwhile is no error.
- Once the backend is stopping, it refuses an open with `E_CONFLICT`. Every other refused call answers
  `E_CANCELLED`.

- End order (`session`): pump returns, session is over, end hook (skipped when detached), last output with the exit,
  out of the registry, done.
- Typed agent input reaches the launch's `input` before the child.
- Lock order: registry, then the terminal's hold. A terminal's events are sent under its hold lock, so a release and
  the next batch cannot swap. No lock spans an await.
- `local::LocalPty::spawn`: on Linux the child dies with the starting thread. Call it on a thread that outlives the
  terminal, never from a blocking pool.
- Hold: a terminal moving between windows keeps its newest 1 MiB; the adopter is told when older output was dropped.
  `end` counts all bytes, dropped ones included.
- Runner session: an output record counts as read only after `on_data` returned. A quit detaches without ending the
  child; the session row stays for the next attach.
