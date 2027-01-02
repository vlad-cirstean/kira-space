# Architecture reference

Distilled in P303, one fact per line. Full earlier text: git show 4e1868e6f0c3:docs/ARCHITECTURE.md.

This file and its topic files in [`docs/architecture/`](architecture/) are **authoritative for the app as it stands today**: facts about the app —
driver/dependency choices, protocol constraints, capability quirks, structural reasons
behind them — organized by subsystem/engine so a future session can look something up without
reconstructing it from phase-history prose. Environment-specific operational notes (running
Docker in Claude Code's own sandbox, working around a proxy block, which env var a headless
Linux box needs) belong in `docs/DEV_ENVIRONMENT.md`, not here.

A topic file may still name Go code that left the tree with the move to the Rust backend. Such a passage states the
behaviour the port must keep; the code is in the reference tree (`KIRA_REFERENCE_DIR`). The phase that ports a
subsystem rewrites its passage.

The tree outranks these files — if they disagree, the tree is right and the doc needs fixing, not
the other way around. Where these files and any chapter's `SPEC.md` disagree (`docs/HISTORY.md (v1)`,
`docs/HISTORY.md (v1.1)`, `docs/HISTORY.md (v1.2)`, `docs/HISTORY.md (v1.3)`, `docs/HISTORY.md (v1.4)`, `docs/HISTORY.md (v1.5)`, `docs/HISTORY.md (v1.6)`, `docs/HISTORY.md (v1.7)`,
`docs/HISTORY.md (v1.8)`),
**these files are authoritative for behavior**: each `SPEC.md` records what that chapter was
*specified* to be, phase by phase, kept as originally written rather than corrected to match later
reality — see each chapter's own `README.md` for what those folders are and aren't.

**Related documents:** [`docs/PERF.md`](PERF.md) (performance budgets and measured results),
[`docs/PACKAGING.md`](PACKAGING.md) (macOS build and packaging verification),
[`docs/design/kira-design-system/`](design/kira-design-system/) (the workbench visual reference),
[`docs/DEV_ENVIRONMENT.md`](DEV_ENVIRONMENT.md) (how to build, run and test this repo in
whatever sandbox a session happens to be in),
[`CLAUDE.md`](../CLAUDE.md) (repo-specific working rules; imports the general
[`docs/WORKING_AGREEMENT.md`](WORKING_AGREEMENT.md)).

## Topic files

One file per subsystem in `docs/architecture/`. Each line names the sections it holds. A new app
fact goes in its topic file; a new topic gets a new file and a line here.

- [`overview.md`](architecture/overview.md): Stack, Invariants, Ids.
- [`adapters.md`](architecture/adapters.md): Adapter contract, Per-database mapping, Per-engine adapter facts, `sslmode` semantics per engine.
- [`storage.md`](architecture/storage.md): Storage (Schema conventions, Query builder, Databases and secrets), Caching, File service, File watching.
- [`ui.md`](architecture/ui.md): UI architecture.
- [`ui-conventions.md`](architecture/ui-conventions.md): Copy and i18n, Consistency conventions, UI leftover conventions, Shared pickers, UI uniformity rules.
- [`process-model.md`](architecture/process-model.md): Process model, including updates and install stepping.
- [`data-program.md`](architecture/data-program.md): Data program (doors over the pipe, start and stop, key, files).
- [`git.md`](architecture/git.md): Git module (Transport, Session model, Go packages, Frontend packages, native code workspace, external file opens, Git graph, Code review, Git blame, Git host abstraction, Azure Repos).
- [`runner.md`](architecture/runner.md): Kira runner (wire protocol: handshake, CBOR frames, smux link).
- [`agents.md`](architecture/agents.md): Agent harness, Hermetic launches, App prompts.
- [`ade.md`](architecture/ade.md): ADE task planner core (Model and scope, Process wiring, Storage, Git facts, Workflows, Run engine, Resume, Restore, Task base and Kira requests, Interactive sessions, Orchestrator tasks, Git through exec, Worktree removal, Tests).
- [`ade-agents.md`](architecture/ade-agents.md): Agent sandbox, Agent launch check, Agent notifications, Prompt routing, Agent usage limits, Worktree setup, Required services.
- [`ade-board.md`](architecture/ade-board.md): Tab counts, Tracked-item updates, Clipboard capture, Frontend, Review code, Stage handover, Pull request glyph, Many branches on a task.
- [`task-files.md`](architecture/task-files.md): Task files, Proof files, Validation proof, Task Files window, Task artifacts.
- [`mobile.md`](architecture/mobile.md): Mobile agents web.
- [`docker.md`](architecture/docker.md): Docker module.
- [`gpui-backend.md`](architecture/gpui-backend.md): GPUI backend seam (frame format, control messages, host calls, generated types).
- [`gpui-testing.md`](architecture/gpui-testing.md): UI specs on GPUI (driver seam, `kira-testhost` protocol, marks).
- [`gpui-ui.md`](architecture/gpui-ui.md): GPUI app (crates, start, slices, state, dependencies).
- [`studio-mcp.md`](architecture/studio-mcp.md): Approvals surface, Studio MCP server (DB MCP).
- [`environments.md`](architecture/environments.md): Environments (files, secrets, binding and precedence, services, migration).
- [`config-files.md`](architecture/config-files.md): Config files, Config sync.
- [`cli-credentials.md`](architecture/cli-credentials.md): CLI credentials: never touched.
- [`security.md`](architecture/security.md): Security surface.
- [`testing.md`](architecture/testing.md): Testing.
- [`check-pipeline.md`](architecture/check-pipeline.md): Check pipeline (where each check runs, stamps).
- [`site.md`](architecture/site.md): Presentation site.
- [`primitives.md`](architecture/primitives.md): Shared primitives to extend, never reimplement.
- [`terminal.md`](architecture/terminal.md): Rust terminals: service, seams, end order, lock order, start thread, hold.
- [`known-open-items.md`](architecture/known-open-items.md): Known open items, the one list of open limitations.
- [`kira-db-state-audit.md`](architecture/kira-db-state-audit.md): kira.db state audit (classes, readers, proposed cuts).
