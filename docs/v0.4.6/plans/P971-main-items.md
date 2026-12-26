# P971 main items: duplication review fixes (shared, shell, api, connect)

Line numbers are from commit 614c0aafa8. Paths are relative to `apps/kira-space-gpui/crates`.

- M1: answer handed to a view goes through `behaviour/answer.rs`. Sites: `api/environments/actions.rs:33`
  `run`, `shell/prompts/work.rs:59` `settle`. Hand-written "read once, log on failure":
  `core/update.rs:134,316`, `core/repos.rs:184`, `core/work/keep_awake.rs:37`.
- M3: copied state belongs to `kira-ui` `controls/tool_button.rs` (`Copied`, `copy_button`). Sites:
  `shell/prepared_bar.rs:36-95`, `shell/operations/mod.rs:84-134,341` and `detail.rs:360`. Copy buttons
  with no check, decided per site by the old web app: `connect/mcp_settings/exec.rs:224`,
  `shell/settings/cli_tools.rs:114`, `hosts.rs:651`, `shell/approvals/kinds.rs:3279`.
- M4: copy and announce goes through core `announce::copy` (guard baseline 8). Sites:
  `connect/menu.rs:76`, `shell/operations/mod.rs:351`, `shell/approvals/kinds.rs:1882`,
  `api/menu.rs:179`; silent same row: `core/view/tabs.rs:246`, `api/environments/table.rs:223,313`.
- M6: settings writes skip the `OrderedWrites` queue and can overtake a patch:
  `connect/mcp_settings/exec.rs:118`, `rule_dialog.rs:252`, `server.rs:152`, `shell/settings/mod.rs:367`,
  `mcp_kept.rs:105`. Owner `SettingsStore::send`. Add a guard for `SETTINGS_SERVICE_SET` outside
  `core/settings.rs`. Correctness issue: add a test.
- M8: restore settle: `ops/automations/restore.rs:217` `answer` and `shell/restore/mod.rs:276` `settle`;
  script terminals open in ops `open_started` and shell `open_scripts`. Owner: core restore module.
  Shell waits and rereads on error, ops does not.
- M10: problem marks: `connect/file_dialog.rs` `Marks`/`line_span` and `shell/settings/llm.rs`
  `Marks`/`line_range`. One owner `ProblemMarks` near the editor.
- Also: `kira-api` `grpc/schema.rs` hand spawn (guard `gpui-hand-pending`) moves to the shared pending
  owner. The 80x24 terminal start size in `shell/restore/mod.rs:28` goes to its existing owner.
- Last: lower dedup and gpui-style baselines to the real counts.
