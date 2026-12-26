# P971 pending, error and spawn: one owner

Finding H1 of the duplication review. Scope: `kira-connect`, `kira-api`, `kira-shell`. `G` =
`apps/kira-space-gpui/crates`. Planned against `a2ddcf4b8d`. `kira-ade` runs in another session; data, git,
ops and review-window follow and use the API below.

## What the source shows

- Dropping a `Call` cancels it (`G/kira-backend/src/backend.rs:203`). An unsent call is never sent
  (`sidecar/outbound.rs:171`); a sent one gets its Go `ctx` cancelled (`internal/sidecar/server.go:353`).
  So `AsyncAction` does more than stop waiting when its view drops: it can stop the write.
- A detached site never cancels. Moving one onto plain `run` changes that. Every write below needs a verdict.
- Go methods that take no `ctx` finish once started. Those that take it stop: `HostsService` build, start,
  stop, recreate and remove, `WorkService.StopAll`, `SessionRestoreService.Restore`,
  `DbMcpService.InstallAgent`.
- **Live defect** in an existing user: `G/kira-shell/src/settings/hosts.rs:101` sends host actions with
  `run_latest`. Start host A, then Stop host B: A's start is cancelled in Go. Closing settings cancels a
  running build. Web runs each mutation to its end.
- `prompts/work.rs`: one `Act` serves the status read and the buttons, so a read that lands late clears the
  pending flag of a running Stop.
- `approvals/kinds.rs:1867` `KeptRow::remove`: `Remove::None` returns after `removing = true`, so it would stay set.
- `kira-query/src/mutate.rs` is unused in production. Only `acceptance.rs` calls it. Delete.

## Reuse search

Read `primitives.md`, `families.ts`; `codegraph_explore` on `AsyncAction`, `error_text`, `Call`, the api, shell
and connect sites, `run_later`, `reread`, `fire`.

| Owner | Verdict |
|---|---|
| `kira-core/src/behaviour/action.rs` `AsyncAction` | Extend: `run_in`, `held` |
| `kira-query/src/error.rs` `error_text` | Reuse. Only text of a failed call |
| `kira-core/src/log.rs` `fire` | Reuse for a write nobody reads |
| `kira-core/src/view/dialog_host.rs` `run_later` | No fit inside `done`: it defers one more turn. Stays for closes asked from a dialog's own update |
| `kira-core/src/behaviour/config_draft.rs` `reread` | No fit for the connection dialog: needs a window, keeps no pending. Its host keeps `lifecycle` |
| `kira-core/src/behaviour/optimistic.rs` | Owns optimistic lists. Nothing of `mutate.rs` is missed |
| Guards | None covers a hand-kept flag. New family below |

## Owner API: `G/kira-core/src/behaviour/action.rs`

`run`, `run_latest`, `abort`, `fail`, `reset` keep their signatures and behaviour. Two additions:

```rust
/// `run` whose `done` gets the window. A closed window counts as a gone view.
pub fn run_in<V, T, F>(&mut self, window: &mut Window, cx: &mut Context<V>,
    select: impl Fn(&mut V) -> &mut Self + 'static,
    work: impl FnOnce(&mut Context<V>) -> F,
    done: impl FnOnce(T, &mut V, &mut Window, &mut Context<V>) + 'static) -> bool;

/// Runs `work` to its end whoever still waits. `landed` always runs, before the waiter hears.
/// A failure nobody waits for is logged.
pub fn held<T: 'static>(cx: &App,
    work: impl Future<Output = Result<T, CallError>> + 'static,
    landed: impl FnOnce(&Result<T, CallError>, &mut App) + 'static)
    -> impl Future<Output = Result<T, CallError>> + 'static;
```

Use: `self.saving.run(cx, select, |cx| held(cx, call.wait(), |result, cx| ..), done)`.

- `held` wraps the future, not the action. It then works with `run`, `run_in` and `run_latest` alike, where a
  `run_held` method would need a windowed and a latest twin.
- `held`: detached `cx.spawn` awaits, runs `landed`, sends over `async_channel::bounded(1)` (already a
  dependency). `try_send` failing on an `Err` means nobody waits: `log::warn`.
- With `held`, `abort` and `run_latest` drop only the wait. Doc comments of both say so.
- `landed` holds what must happen without the view: invalidate, bind a tab, answer a waiter. `done` holds what
  only the view needs.
- `run_in` and `run_latest` share one private step that clears pending, then runs `done` or records the
  failure. No second copy.
- Rule for a verdict: a write is held unless its owner cannot drop while it runs. A read never is.

Later packages: ops `run_dialog.rs`, `confirm.rs` `held`, both `restore.rs`, and data dialogs take
`run_in` plus `held`. `Ok` answers with per-item errors stay in `done`.

## Sites that move

"Outlive" is whether the work must survive its view.

| Site | Outlive | Change |
|---|---|---|
| shell `prompts/work.rs:52-125` | Buttons yes: Go closes the prompt before it answers, and `StopAll` takes `ctx`. Reads no | `Act`, `settle`, `run` go. Fields `read` and `act: AsyncAction`; `press` runs `act` with `held`. Pending is `act` only, as web. Shown error: `act`, else `read` |
| shell `restore/mod.rs:145` `submit` | Yes, `Restore` takes `ctx` | `restoring: AsyncAction`, `held`. Shown pending is `restoring.pending() \|\| answered`; `answered` falls when `settle` ends. `pending` and `call_error` go. Per-item errors stay in `done` |
| shell `approvals/kinds.rs:1867` `KeptRow::remove` | Yes: a card or pane can close | `removing: AsyncAction`, `held`. Pick the call first; `None` returns before the run. Shown error: `removing`, else `refusal` |
| api `ops.rs:453` `after_dialog` (import, export) | Yes: the write follows a file dialog | `transfer: AsyncAction`; both calls in one spawned future inside `held`. A dismissed dialog is `Ok(None)`. Import's `refresh` moves to `landed` and runs on failure too. `busy` and its two early returns go. Make the file dialog call inside `work`: a refused run must open no dialog |
| api `environments/secrets.rs:110` `submit` | Yes | `saving: AsyncAction`, `run_in` plus `held`; `refresh` in `landed`. `open` calls `abort` and `reset`; `close` does not, so a closed dialog's failure still shows on the list. `opened` goes. A failure under another secret is logged by `held` |
| api `http/dialogs.rs:364` `SaveDialog::submit` | Yes: tab binds, close question waits | `saving: AsyncAction`, `run_in` plus `held`. Work: create, then adopt history. `landed` on `Ok`: invalidate, bind through the window handle, send `true`. On `Err`: hand `done` back to a live dialog, else drop it, which its receiver reads as not saved. `done` closes the dialog |
| api `http/settings.rs:453` `clear_jar` | Yes | `jar: AsyncAction`, `held`; `jar_error` goes |
| api `request/history.rs:176`, `:208` list and entry reads | No | `listing` and `opening: AsyncAction` with `run_latest`; `listed` and `viewed` go. `show_live` calls `opening.abort()` |
| api `environments/history.rs:36` | No | `history_read: AsyncAction`, `run_latest`; `close_history` aborts. `history_asked` goes |
| connect `file_dialog.rs:622` `refetch` | No | `lifecycle.run`. Today a second press runs two rereads; `keep` could then write twice |

Shared error lines (`panel.error`, history, variables): the view shows the action's error, else its own field.
Dismiss and any later success clear both. A later failure of another write resets the action first, so the
newest failure shows. One small method per view, not a new helper.

Existing users that need `held`, same commits as their crate:

| Site | Why |
|---|---|
| shell `settings/hosts.rs:101` `send` | The defect above. `run_latest` stays: the newest action's failure shows |
| connect `mcp_settings/server.rs:167` install | `ctx`; a CLI spawn of up to 30 s dies with the pane |
| connect `mcp_settings/scripts.rs:52` toggle, shell `settings/mod.rs:355` save | Several calls in a row: a drop between two loses the later ones |
| connect `file_dialog.rs:580` flush | Typed secrets; an unsent call is dropped. `invalidate` to `landed` |
| `run_latest` writes: shell `settings/mcp_kept.rs:102`, `settings/config_sync.rs:122`, `config_sync/review.rs:131` | A newer write drops an unsent older one. Moves with `invalidate` or shared status in `landed` where present |

Writer checks the other `run` calls of the three crates against the verdict rule and lists each in the commit
body. Not verified here one by one.

## Sites that stay by hand

| Site | Why |
|---|---|
| shell `approvals/mod.rs:161` `answer` | State is per item, many ids per call, owned by the view model. Text changes |
| shell `settings/mobile.rs:85` `apply` | Keyed: several writes at once. Failure is only logged; a push outranks the answer |
| api `ops.rs:39` `run`, `answer`; `environments/actions.rs:33` `run`; `request/history.rs:241` deletes | Overlapping writes with no pending state. `run` would refuse the second. Merging them is M1 |
| api `request/mod.rs:219` `settle_write` | Conflict question and a waiter to answer; no flag |
| api `ops.rs:319` `open_loaded` | Several rows may open at once; not found still opens |
| api `grpc/schema.rs:206`, `grpc/call.rs`, `http/send.rs` | Op id to cancel in Go, key and debounce, stream events. More than one write's state |
| connect `engines.rs:146` `choose_sqlite`, api `request/tab.rs:578` `choose_file` | One file question, no state (M1) |
| `Option<Result<..>>` reads: api `http/compare.rs:171`, shell `kinds.rs:1809`, `:2382`, `approvals/response.rs:181`, `settings/llm.rs:184`, `:234` | Answer and failure are one value; no flag to forget (M1) |
| shell `restore/mod.rs:83` fetch, `:111` claim; `settings/cache.rs:102`, `:115` | Poll or probe; failure shows nothing |
| shell `prompts/prepared.rs:69`; connect `menu.rs:55`, `panel.rs:184` | One call per item, or the failure goes to a tree row |

Three write-and-forget sites become `log::fire`: connect `menu.rs:179`, shell `settings/agent.rs:271`,
`restore/mod.rs:137` dismiss. That now logs a failure the first and last dropped silently.

## Error text

- `error_text` instead of `error.to_string()` on a `CallError`: `prompts/work.rs:73` (goes),
  `approvals/mod.rs:176`, `settings/llm.rs:243`.
- Not call errors, keep: `ops.rs:345`, `grpc/view.rs:155` (a push that did not decode), `connect/menu.rs:161`.
- Log lines keep the raw cause.
- `kira-git-state/src/ops.rs:180` has its own `error_text` without the `E_CONTRACT` sentence. Git package.

## Deletion: `kira-query/src/mutate.rs`

Remove the file, `pub mod mutate`, and in `acceptance.rs` the helper `optimistic_write` with its five tests
(`a_failed_write_restores_the_value`, `rollback_is_skipped_after_a_newer_write`, `two_writes_refetch_once`,
`a_second_write_is_refused_while_one_is_pending`, `a_write_marks_its_keys_stale`). Drop `Mutation` from the
"Server state (GPUI)" row and "or a mutation" from the comment on `client::call`. Refusal is tested in
`action.rs`, invalidation in `acceptance.rs`, rollback belongs to `optimistic.rs`.

## Guard and table

- `families.ts`: `gpui-hand-pending`. A unit that both spawns and clears a flag:
  `/^(?=[\s\S]*\bspawn(?:_in)?\()(?=[\s\S]*\.(?:pending|busy|saving|removing|sending|loading|starting|opening|fetching|updating|copying|resuming|writing|retrying|running)\s*=\s*false\b)/`.
  `notIn`: `kira-core/src/behaviour/action`, `kira-core/src/dialogs/confirm`, `kira-query/src/hydrate`.
- About 28 hits outside the owners now, by a throwaway scan. This plan removes 5; `grpc/schema.rs` stays. Add the measured count
  to `baseline.json` by hand once: `--update` refuses a new key. Each later package lowers it.
- Limits: it misses a flag cleared in another function (`restore/mod.rs`), a set, and turn counters. Review
  covers those.
- One hit and one non-hit row in `families.spec.ts`.
- `primitives.md`, "Backend write with pending and error (GPUI)": add `run_in`, `held`, the family, and "a
  write that must outlive its view is `held`". Same commit as the family.

## Specs

Rust in `action.rs` (`gpui::test`; cancellation and ordering, inside the unit-test bar):

1. `held`: drop the owner before the answer. Work ends, `landed` ran once, `done` never.
2. `held` in `run_latest`: a second run. Both works end, both `landed` ran, only the second `done` ran.
3. `held`, then `abort`, then `run`: the old answer changes neither pending nor error of the new run.

`run_in` gets none: thin.

UI, one new file `apps/kira-space/tests/ui/async-outlive.spec.ts`, mocks with `hold: true` and
`control.release`. The mock must show a cancelled call as cancelled; if the driver cannot, the Rust tests carry
it and the case is dropped, not weakened.

- Hosts: Start on one host held, Stop on another. The first call is not cancelled.
- Stop work prompt: press Stop while the status read is held, release the read. Buttons stay inert.

Must stay green unedited: `quit-confirm`, `stop-work`, `session-restore`, `hosts`, `settings-llm-prompts`; in
`studio/`: `collections`, `api-save-history`, `api-tab-close`, `api-request-conflict`, `api-variables-matrix`,
`api-secret-reveal-isolation`, `http-history`, `http-variables`, `http-request`, `kept-variables`,
`kept-variables-user`, `connection-files`, `connection-form`, `approvals-exec-kept`.

Spec-lock: spec file and its row in one commit with only locked files, after the code:
`bun scripts/checks/specLock.ts --row p971-async "<reason>"`.

## Work order

One writer. Commit and land step 1 early: `kira-ade` and later packages wait for it.

1. `action.rs` with Rust tests; `mutate.rs` gone.
2. Shell, hosts defect first.
3. Api. 4. Connect.
5. Family, baseline, table row. 6. Spec commit.

Own crates: `kira-core` (`behaviour/action.rs` only), `kira-query`, `kira-shell`, `kira-api`, `kira-connect`.

| Other writer | Overlap |
|---|---|
| kira-data and kira-ui table | None in source. `families.ts`, `baseline.json`, `primitives.md`: additive rows |
| git, ops, review looks | None in source. Same three files |
| Forms spacing, diff highlighting | Render code of `http/dialogs.rs`, `environments/secrets.rs`, `connect/file_form.rs`, `settings/*`. This plan edits state and submit functions there, and in render only the flag reads. Rebase before steps 3 and 4 |
| kira-ade session | Reads `action.rs`; must not edit it |

## Risks

- `held` on a read keeps useless work alive. Reviewer checks that only writes are held.
- `landed` runs inside an app update with no view borrowed; it must not assume a window. `SaveDialog` binds
  through the handle, and a closed window skips the bind, as today.
- `SaveDialog`: `true` now reaches the close question before the dialog closes itself. `api-tab-close` covers it.
- `run_latest` clears the error at the start, not at the answer: history and variables lose their error line
  during a reread. It also notifies at the start; `follow_history` runs it once per request and send, so no loop.
- Errors shown from two places: dismiss must clear both, else the line returns.
- `QuitPrompt::new` and `StopWorkPrompt::new` must build `Self` before the read starts.
- Secrets: `SecretsSection` still moves the typed value straight into the call args. `held` logs the backend's
  error only, never args.
