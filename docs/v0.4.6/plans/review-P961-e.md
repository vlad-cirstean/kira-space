# P961 stream E review packets

- Packet 1: base 25e671289. Slices: ADE state rules (board, plan, drop, needs-you, activity, links),
  twin cases, Plan view (bands, cards, branch rows, history, load all). Tier: logic and view. Web
  lines: `frontend/src/ade/v2/{board,plan,links}`.
- Packet 2: base 9dc8d0b43, tip stream/p961-e head, on chapter c111690d2. Slices: Plan scroll and
  selection, Refresh all, branch tag and pull request glyph rules, branch row marks, card head and
  fold toggle, drag a card to a day (`SetPlan`), history rows, day menu and day-off confirm. Tier:
  logic (`kira-ade-state/src/board/{tags,drop,calendar}.rs`) and view (`kira-ade/src/plan*`). Web
  lines: `plan/{AdePlanView,AdeTaskCard,AdeBranchRow,AdeBranchMarks,AdeBranchChips,AdeDayBand,
  usePlanDrag}`, `board/{dropPlan,menu,branchState}.ts`, `pr/prGlyph.ts`.
- Specs: 35 of stream E's 215 pass; 180 stay pending.
- Not built (stream E is not done): E1 writes beyond Refresh all, plan drag and day off; shell bar,
  capture, later, add, request, status, row and task menus, row actions, rebase and force push; E3
  links strip, sessions, services, sandbox; phone twins of those views.
- Gaps in built views: no drag auto-scroll; no overdue or overflow buttons; card lead slot is empty
  (session indicator is E3); no waiting line, question chip or step tooltip on the status cell; no
  branch row actions, menu or copy; chips and base marker have no tooltip; the pull request tooltip
  is its title only.
- No twin cases yet for branch tags, chips, pull request glyph, drop slot or day menu.
- Blocked outside the stream: `ade-main-tab` and the task panel tabs are wave 2 (most failures);
  `aria-current`, `data-sonner-toast` and off-screen `toBeVisible` are in `requests-P961.md`; specs
  using `data-state`, `[aria-hidden]`, `class` or `opacity` need a `@web` tag or a `data-*` rewrite.
- `bun scripts/dedup/ratchet.ts` fails (`rs.prod` 885 against 30, `family.cache`, `family.debounce`).
  The entries naming `kira-ade` are matching `use` blocks; the other two families name no file of
  this stream.
- Packet 3: on chapter/v0.4.6, tip stream/p961-e head. Slices: task and branch row menus with their
  writes (force push, rename, estimate, archive), shell bar, capture, Later page, add popover with
  notes editor and pasted link or issue, card session indicator and newest reply, repo chip hue,
  branch row and pull request hover cards, archived finder. Tier: view (`kira-ade/src/plan*`) and
  logic (`kira-ade-state/src/{task_sessions,board/tags}.rs`); git writes (force push, archive) high.
  Web touched: sessions indicator states `data-sessions` (was `data-state`).
- Specs: 76 of 230 E spec tests pass, 154 fail. Packet 2's "Not built" and "Gaps" lines are
  superseded by the two below.
- Not built, not blocked: rebase, change base, merge and start-agent dialog (`ade/v2/dialog`), row
  fix menu items, `ade-branch-review` and `ade-rebase` row actions, send-to-agent in the at-risk
  archive dialog; phone twin cases for every view since packet 1; history day bar and "current work";
  plan drag auto-scroll, overdue and overflow buttons, day bars, stop-work confirm.
- Waiting on wave 2 task panel: links strip, sessions, services, sandbox, task branch menu, archived
  panel and Restore, main-tab last-said (87 of the failures name `ade-main-*` or `ade-panel*`).
- Deviations: at-risk archive dialog cannot send to an agent; popovers are 288 px (web 480); notes
  use the code editor in Markdown, without the web's rich toolbar, with their own placeholder;
  `painted()` of 4096 zeros covers the editor's sizing run; `{agent}` is passed by hand until the
  shell calls `set_message_defaults`; finder shows the archive date without the time; branch tip
  name has no repo hue; the tip keeps a local key-value list (kira-ui's takes strings only).
- `bun scripts/dedup/ratchet.ts` still fails on the chapter total (`rs.prod` 287 against 30); no
  entry names `kira-ade` or `kira-ade-state`.
