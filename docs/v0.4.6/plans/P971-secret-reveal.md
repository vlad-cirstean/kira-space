# P971 secret reveal: one owner

Finding H3 of the duplication review. `G` = `apps/kira-space-gpui/crates`. Planned against `be2ed40448`.

## What the source shows

- Grace times are right today and both stay. Web has two: `REVEAL_MS = 60_000` for a kept variable
  (`studio/kept/useKeptReveal.ts:8`) and `TIMING.revealGrace` = 5 min elsewhere
  (`packages/workbench/src/behaviour/timing.ts:38`, mirror of Go `localauth.GraceWindow`). No unifying
  to one number.
- Go `GraceWindow` is another thing: how long one OS login covers further reveals. Unchanged.
- There is a fourth copy of the gate: `G/kira-connect/src/menu.rs:369` `reveal_uri` (Copy URI). It
  shows nothing, so it has no grace.
- `Secret` (`core/work/git_credential.rs`) hides its text from `Debug`. It does not zero memory, and no
  crate here does. Plan makes no such claim and adds no such crate.
- Late answer in api: `Revealed` has no token. Reveal a history entry, close, reopen, then the answer
  lands: value shows without a press. Closed without reopening, it sits in memory for the grace.
  Web `variableSet.ts` `revealHistoryEntry` has the same hole. Web's other three surfaces have a token
  (`curl.ts` `openSeq`, `useKeptReveal.ts` `generation`, `SecretInput.vue` `seq`): that is the rule to
  follow.
- Copy as curl with two or more secrets: `show_secrets` starts all reveals at once. Where the OS cannot
  authenticate, each question declines the one before (`ConfirmDialog::ask`), so only the last secret
  can show. Web asks one after another.
- Connection dialog: web drops a shown value and a waiting answer when its field unmounts (mode switch,
  other tab, engine picker). GPUI keeps both.

## Reuse search

Read `primitives.md`, `families.ts`; `codegraph_explore` on the three sites, web owners and each row.

| Owner | Verdict |
|---|---|
| `api/environments/reveal.rs` `Revealed`, `Revealer`, `reveal` | Base of the new owner: keyed, `Secret`, mask. Moves to core, gains ticket and grace |
| `connect/file_secrets.rs`, `shell/approvals/kinds.rs` `KeptRow` | One key each; their `asked` counters and timers go |
| `kira_core::view::confirm::ask_either` | Reuse. A no must end the ask, so not `ask_view` |
| `kira_core::view::dialog_host::run_later` | Reuse for the window after grace ends |
| `kira_core::timer::Debounce` | Reuse for grace, one per shown key. Replaces two hand-kept timer tasks |
| `kira_core::behaviour::action::AsyncAction` | No fit for the gate: one run, no key, no question between two calls, and `abort` cancels the call. Reuse for the curl dialog's variable listing |
| `kira_core::view::config_secrets` | No fit: enters secrets, never shows one |
| `kira_core::work::git_credential::Secret` | Reuse, stays where it is |
| Guards | `gpui-confirm`, `debounce` hold as they are. None covers the gate: new family below |

## Owner: `G/kira-core/src/view/reveal.rs`

Names are proposals, behaviour is fixed.

```rust
pub const GRACE: Duration = 5 min;        // mirrors localauth.GraceWindow
pub const KEPT_GRACE: Duration = 60 s;    // a kept variable, as the web

pub struct Answer { outcome: String, value: Option<String>, error: Option<String> }
// From<environments::RevealResult>, From<bridge::KeptReveal>; connect picks password or uri itself

pub struct Ask { /* call(confirmed, cx) -> Task<Result<Answer, CallError>>, question, failed text */ }
pub enum Outcome { Shown(Option<Secret>), Cancelled, Failed(String) }

/// The gate alone: call, ask when told to, call again. For a use that keeps nothing.
pub fn gate(ask: Ask, window: WindowId, cx: &mut App,
    wanted: impl Fn(&App) -> bool + 'static, done: impl FnOnce(Outcome, &mut App) + 'static);

pub trait Reveals: Sized + 'static {
    type Key: Clone + Eq + Hash + 'static;
    fn revealed(&mut self) -> &mut Revealed<Self>;
    fn ask(&self, key: &Self::Key, cx: &App) -> Ask;
    fn failed(&mut self, key: &Self::Key, message: String);
    fn shown(&mut self, key: &Self::Key, window: &mut Window, cx: &mut Context<Self>) {}
    fn expired(&mut self, key: &Self::Key, window: &mut Window, cx: &mut Context<Self>) {}
    fn settled(&mut self, key: &Self::Key, window: &mut Window, cx: &mut Context<Self>) {}
}

impl<V: Reveals> Revealed<V> {
    pub fn new(grace: Duration) -> Self;
    pub fn get(&self, key) -> Option<&str>;      // also while masked
    pub fn is_visible(&self, key) -> bool;
    pub fn is_pending(&self, key) -> bool;       // until the last answer, question included
    pub fn toggle_mask(&mut self, key) -> bool;  // false: nothing held
    pub fn take(&mut self, key) -> Option<Secret>; // moves the text out, key stays shown
    pub fn forget(&mut self, key);
    pub fn forget_where(&mut self, matches: impl Fn(&V::Key) -> bool);
    pub fn forget_all(&mut self);
}
pub fn reveal<V: Reveals>(view: &mut V, key: V::Key, window: &mut Window, cx: &mut Context<V>);
```

Rules:

1. Each `reveal` takes a ticket from one rising counter and stores it under its key. An answer counts
   only while its key still holds that ticket. No public way to store a value without a ticket.
2. `forget*` drops value, mask, timer and ticket together. `Revealed` offers no way to drop only some.
3. `wanted` runs after each answer and after the question. Not wanted: no second call, no message,
   nothing kept; the text is dropped as `Secret`, never logged.
4. A new `reveal` of a key replaces its ticket; the old question's decline must not clear the new one.
5. A call in flight is not cancelled, as today and as web. Its answer is dropped.
6. A question that is declined, or that no window can show (`ask_either` gives `false`), is
   `Cancelled`. `done` runs at most once.
7. `"confirmation-required"` after a confirmed call is a failure, as today.
8. `"revealed"` with no value shows nothing (web `runReveal`). Connect maps a null password or URI to
   `""` in its `Answer` (web `?? ''`); Copy URI keeps null and says no URI is stored.
9. Grace starts when a value lands and does not slide. At its end the owner forgets the key first, then
   calls `expired` through `run_later`: a gone window never keeps the owner's value.

## Per site

| Site | Change |
|---|---|
| `kira-api/src/environments/reveal.rs` | Keeps `Key`, its calls and questions, `eye_button`. `Revealed`, `Shown`, `keep`, `reveal`, `ask_reveal`, `GRACE` go |
| `kira-api/src/environments/view.rs`, `cells.rs`, `history.rs`, `environments.rs` | Implement `Reveals`; `forget_history` becomes `forget_where` over `Key::History` in open and close |
| `kira-api/src/http/dialogs.rs` `CopyDialog` | Queue of keys: next `reveal` starts in `settled`, so also after a cancel or failure. Listing through `AsyncAction::run_latest`. Hide: abort listing, empty queue, `forget_all` |
| `kira-connect/src/file_secrets.rs` | `SecretKind` is the key. `SecretField` loses `asked`, `grace`, `revealed`. `shown`: typed text present, then `forget`; else `take` into the read-only input. `expired`: `clear` |
| `kira-connect/src/file_dialog.rs`, `file_form.rs` | Mode switch, leaving General, engine picker, and a saved or usable flag that flips: forget both keys, un-show, empty an input that held a shown value through the `written` path. Typed text stays |
| `kira-connect/src/menu.rs` | `reveal_uri` and `confirm_reveal` become one `gate` call, always wanted |
| `kira-shell/src/approvals/kinds.rs` `KeptRow` | Key `()`, `KEPT_GRACE`. `revealed`, `revealing`, `asked`, `grace`, `reveal`, `show`, `confirm` go. `hide` is `forget(&())`. Eye disabled by `is_pending` |

Question and failure texts stay per surface: password, URI, variable, history and kept each have their
own words.

## Behaviour

| | Variables and history | Copy as curl | Connection dialog | Kept variable | Copy URI |
|---|---|---|---|---|---|
| Grace | 5 min | 5 min | 5 min | 60 s | none |
| Eye on a shown value | masks; next look needs no gate | Hide forgets all | forgets | forgets | - |
| Forgets on | view drop; history on open and close | hide, close | hide, field gone, dialog close | hide, row drop | - |
| Late answer | dropped (**fix**, web has the hole) | dropped (**fix**, as web) | dropped; now also after a field is gone (**fix**, as web) | dropped, as now | copies, as web |
| Several at once | independent keys | one after another (**fix**, as web) | independent keys | one per row | - |
| Failure text | variables error line | dialog alert | under the field | under the row | tree row |

Rest is unchanged. Typing while an answer is under way keeps the typed text, as GPUI does now.

## Guard and table

- `families.ts`: `gpui-reveal-gate`, `rs.body: /"confirmation-required"/`, `notIn` `crates/kira-core/`,
  `lib: { rs: /\breveal::(?:gate|reveal)\(/ }`. Baseline zero.
- `primitives.md`: row "Gated secret reveal (GPUI)", owner `core/src/view/reveal.rs`, that family. Text
  says: a stored secret shown or copied behind the OS gate; never an outcome match, ticket or grace
  timer in a screen.
- Both in the commit that adds the owner and moves the last site.

## Specs

Rust, in `reveal.rs` (`gpui::test`, answers held by a channel; concurrency, so inside the unit-test
bar). Test values are made-up words.

1. Late answer: `reveal`, `forget_where`, then the answer. `get` is `None`, nothing pending, `shown`
   and `failed` never ran. Same key asked again and answered: the new value shows, the old never does.
2. Question open, `forget`, then yes: no second call. Question replaced by a new ask of the same key:
   the new ask stays pending and shows.
3. Grace: held until its last tick, gone after; a second reveal starts a full new grace; `expired` ran
   once.

UI, new file `tests/ui/studio/secret-reveal-late.spec.ts`. Mocks use `hold: true` and
`control.release`, both present; no harness change.

- History: press the eye with the answer held, close, reopen, release. Entry stays masked and its text
  is nowhere on the page.
- Curl, two secrets, both `confirmation-required`: questions come one by one, both values show.
- Connection: press the eye held, switch mode, release, switch back. Field is empty and masked.

First test fails on web by its own hole. No web fix: P968 deletes that code. If P968 has landed, no
tag; else that test carries `@desktop` in its title and the lock file's `desktopAdded` goes up by one.

Existing specs that must stay green unedited: `secret-reveal`, `credential-reveal`, `http-variables`,
`http-curl`, `api-secret-reveal-isolation`, `kept-variables-user`, `e2e-exec-secret`, `confirm-focus`
(all in `tests/ui/studio/`). Go side is unchanged and its reveal flows are covered; no new Go test.

Spec-lock rule: spec file and its row go in one commit holding only locked files, made after the code
commits: `bun scripts/checks/specLock.ts --row p971-reveal "<reason>"`, which writes
`spec-lock/p971-reveal.json`. No Rust, docs or guard file beside them. Rows are append-only.

## Work order

One writer; steps depend on each other. Commit per step.

1. Owner and Rust tests, api moved.
2. Connect: dialog, then menu.
3. Shell. Guard and `primitives.md` row here, since the last copy goes here.
4. Spec commit.

Own crates: `kira-core`, `kira-api`, `kira-connect`, `kira-shell`. No file of the table writer
(`kira-data`, `kira-ui` table, resize and list row) is touched; `kira-ui` is not touched at all. Shared
with that stream: `families.ts`, `primitives.md`, `scripts/dedup/baseline.json`, additive hunks only.
Extra wave-gate items: the specs above.

## Risks

- Security: a value that skips the ticket. Rule 1 keeps the store private; reviewer checks no site
  copies `get` into its own field. Rendered text, clipboard and the connect input are copies as today.
- Dropping a `Debounce` from inside its own run: `KeptRow::hide` does it now; test 3 covers it.
- `Revealed<V>` is borrowed from the view while hooks take `&mut V`: release the borrow before each hook.
- Curl one by one: with OS login the first grant covers the rest, so no added prompts.
- `kinds.rs` is a hot file: rebase before step 3.
