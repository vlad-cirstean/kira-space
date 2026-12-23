# Review: P959 test harness

Base `fe37d77ea^` (`9e536dbda`), pin `ef67da929`. Scope: `testing/ui/**`, `tests/ui` fixtures and support, codemod, compare,
guards (spec lock, pending, N28), mock carriers, slick-grid fix. Not in scope: Stream B's Rust host, converted spec bodies.

Method: read, plus small unit probes of compare, N28, `countWebOnly` and `selectors.ts`. No build, no UI spec, no GPUI run. Items
marked "probed" were reproduced; the rest come from reading.

`D/` is `packages/workbench/src/testing/ui/driver/`. State of every finding: open.

6 Important, 14 Minor.

## Important

### H1. Hidden claims pass on GPUI for an element that is only scrolled out or clipped

`D/gpuiExpect.ts:158-176`, `D/gpui.ts:881-886,940-948`, `D/selectors.ts:122-124`, `D/contract/cases.ts:166-185`

- Scenario: a dialog button must go away. The GPUI screen leaves it drawn below the fold of its scroll box. `toBeHidden`,
  `not.toBeVisible`, `waitFor({ state: 'hidden' })` and `isHidden` pass. The same claims fail on web, where the element counts as visible.
- Plan makes `toBeVisible` stricter on purpose. Negated, the same rule is looser, which the plan does not mention. The contract
  asserts the loose result as correct. About 60 visibility claims exist in specs and helpers.
- Fix: positive claims keep the content-mask rule. A hidden claim holds only for no element or an empty box. An element laid out but
  clipped fails both directions, with a message that says so. Change the contract case to match.

### H2. A state class mapped to its own mark id can never match beside the element's id

`D/parts.ts:22-25,44-51`, used at `tests/ui/studio/data-view.spec.ts:925,928`, `studio/interaction.spec.ts:665`,
`ade-v2-review.spec.ts:394`

- On web one element carries `grid-cell` and `.kira-cell-selected`. On GPUI `[data-testid="grid-cell"]${part('grid-cell-selected')}`
  becomes two different `data-testid` conditions on one mark. It matches nothing (probed).
- Scenario: positive uses can never pass. A count of 0, a hidden claim or a `not` filter built the same way passes with the wrong cells
  selected. The four uses today are positive, so today's cost is false reds; the next negated one is silent.
- Fix: state parts use `attr` on the owner's mark, as `grid-cell-active` does: selected, date, message, sha, top viewport, inserted and
  deleted lines. `checkSelector` throws when one compound holds two different `data-testid` values.

### H3. Compare calls an equality turned into a substring match "allowed"

`scripts/spec-conversion/compare.ts:354-381`

- Probed: `expect(await l.evaluate((e) => e.textContent)).toBe('abc')` to `await expect(l).toContainText('abc')` prints a note, no
  FAIL. Same for `toEqual(['a', 'b'])` on a list to `toContainText(['a', 'b'])`, which also drops the length check.
- Scenario: a converted spec accepts "abc: failed to load" and compare exits clean. Only the `toContain` direction is checked.
- Fix: `toBe`, `toEqual`, `toStrictEqual` map to `toHaveText` only; `toContainText` needs `toContain` before.

### H4. Compare is silent on lost actions, changed constants and lost helpers

`scripts/spec-conversion/compare.ts:262-311`

Each case below was probed and gives no output at all, not even a note:

- a `click` dropped before a claim that already held;
- `{ force: true }` added to a click;
- a test-local constant changed: `const want = 'x'` to `const want = ''`, with `toBe(want)` unchanged;
- a read replaced by a value: `const n = await l.count()` to `const n = 3`;
- a dropped call to a helper that asserts but is not named `expect*` or `assert*` (`checkGrid(page)`);
- `test.describe('d')` to `test.describe.skip('d')`. `lint:skips` catches this one, compare does not.

Scenario: a writer converts a test, loses the step under test, the claim holds from the start state. Web and compare are green.
A changed subject is only a note, also when the new selector finds nothing and the claim is a count of 0 (probed).

- Fix: compare an ordered list of awaited calls per scope (name, literal arguments, options) after the codemod's own renames. Fail on
  a lost call, on new `force`, and on a changed initializer that a claim reads. Fail on a changed subject under a negated, hidden or
  count-0 claim unless the pair is in the codemod's table.

### H5. A test can leave the GPUI run without the lock noticing

`apps/kira-space/playwright.gpui.config.ts:32`, `scripts/checks/specLock.ts:18-26,110-119`

- The config drops every title matching `/@web\b/`. The lock counts `/@web(?![\w/-])/`. `@web-only` and `@web/x` are dropped and not
  counted (probed). One tag on a `describe` counts 1 and drops all its tests. Adding a test under it changes no count.
- The lock covers neither `playwright.gpui.config.ts` nor `apps/kira-space/tests/support/`, `kira-backend/src/fake.rs` or
  `scripts/checks/{specLock,gpuiPending,specNeutral}.ts`. A `grepInvert` entry or a longer timeout needs no row.
- `scripts/checks/gpuiPending.ts:50-62`: any new row for a spec file lets any number of its tests become pending, whatever the reason says.
- Fix: one exported regex for config and count. Count tests, not tags (parse with `astWalk`, or read `--list` output). Add the
  files above to `LOCKED`. Require the pending key, or its count, in the row's reason.

### H6. A spec can see its driver and can swallow its own failures

`apps/kira-space/tests/ui/fixtures.ts:126`, `D/web.ts:197-207`, `D/gpui.ts:215-224`, `scripts/checks/specNeutral.ts:13-28,92-126`

- The spec fixtures export `report`. Its result carries `driver`, so a spec can branch and assert less on GPUI. It also drains misses,
  errors and raw text, so a spec that calls it passes with a missing mock or a logged app error: teardown finds nothing left.
- N28 does not flag it (probed). N28 also misses, all probed: `process.env.KIRA_UI_DRIVER`, `inMockPage`, `clipboardWrites`,
  `page['evaluate']`, `const { evaluate } = page`, `dispatchEvent`, `setContent`, `#app`, `[class*="slick"]`, and a class selector held
  in a constant.
- Fix: export `report` from the contract's own entry only. N28 flags `report`, `KIRA_UI_DRIVER`, `inMockPage`, `addMockScript` and any
  `webOnly` browser reader in a spec, computed and destructured browser members, id and `[class` or `[id` selectors, and resolves a
  selector constant of the same file.

## Minor

### H7. Lock and pending checks compare with local `HEAD` only

`scripts/checks/specLock.ts:56-93,121-133`, `scripts/checks/gpuiPending.ts:64-75`

- Scenario: a commit made with a skipped hook rewrites ids and adds pending keys with no row. In CI `HEAD` equals the working
  tree, so nothing differs and every later run is green.
- Fix: check the rows alone: per path, each row's `old` equals the previous row's `new`, and the last `new` equals the file's id. Keep
  the initial ids in the lock for that. Compare pending keys with the merge base in CI.

### H8. `settle` can wait forever on web

`packages/workbench/src/testing/ui/mockRuntime.ts:171-192`

- Scenario: a call is held, the page reloads, the browser aborts the request, `requestfailed` removes it. The spec then releases it and
  line 176 adds it again. No later event removes it. The next `settle(page, reason)` hangs to the test timeout.
- Line 184 also removes the call before `delivered` has sent its pushes. With two pushes for one call `settle` may return before the second.
- Fix: remember failed requests and do not add them back. Remove a call after `delivered` ends.

### H9. A dead host is not a failure when the test makes no further request

`D/gpui.ts:196-213`, `D/host.ts:128-142`

- Scenario: `kira-testhost` aborts after its last reply (abort in a drop, stack overflow). `endContext` returns `[]` when
  `host.exited`, `close` reports nothing, the test passes and the next one starts a new host.
- Fix: `close` adds `kira-testhost exited` with the kept log lines when the host ended while the context was open.

### H10. Reload on GPUI carries and drops the wrong state

`D/gpui.ts:183-200,512-514`

- `endContext()`'s leaks are dropped, so a view leaked before a reload never fails.
- `timers` is shared: a mock timer of the old realm still fires and pushes its event into the new view.
- Storage sent is the preset only, not what the app wrote. "Is not kept over a reload" passes on GPUI without the feature. 15 specs
  and helpers reload.
- `now` is sent as first given while `timers.now` has moved, so the app's clock goes back.
- An answer of the old view is dropped only if call ids never repeat. The protocol text does not say so.
- Fix: keep leaks for `close`, clear old timers, let the host return written storage on `close`, send the current wall time, and state in
  `docs/architecture/gpui-testing.md` that ids never repeat in one process.

### H11. Order between answers, events and stream bytes is lost

`D/gpui.ts:142-144,366-388`

- Three queues, one item of each per turn, answer first. An event a mock emits before two answers can arrive after the first of
  them. A spec for a push that races its answer checks another order than the mock wrote.
- Fix: one queue, in arrival order.

### H12. The "must fail" contract cases do not prove that a test fails

`D/contract/cases.ts:428-476`

- They read `report()`, which drains the record. None shows that fixture teardown turns a miss, panic, log line, raw text or leak into a red
  test. Deleting `packages/workbench/src/testing/ui/fixtures.ts:241` leaves the contract green. There is no leak case.
- `cases.ts:309` is titled "and not before its time" and never checks before the time.
- Fix: a small nested run (or `test.fail`) per kind that expects a failed test. Before the debounce time assert the old text.

### H13. Blank run does not separate failures outside `expect`

`scripts/test-ui-gpui.sh`, `apps/kira-space/playwright.gpui.config.ts:39`

- Plan: every pass is vacuous, every failure outside an `expect` is listed apart. Only the `line` reporter runs; a `boundingBox` that
  throws looks the same as a caught claim. The blank run would overstate what the assertions prove.
- Fix: script over the JSON report with three lists: passed, failed in `expect`, failed elsewhere.

### H14. Call trace is written, nothing reads it, and it skips a class of misses

`packages/workbench/src/testing/ui/fixtures.ts:67-78`, `packages/workbench/src/testing/ui/mockRuntime.ts:163-170`

- The plan's comparison, proven on a wrong, a missing and an extra call, does not exist.
- A web call with no FQN entry is answered 422 but neither logged nor counted as a miss. Traces of web and GPUI then differ, or the
  gap stays unseen.
- Fix: add the comparison with its probe case, or move it by name to H2's row. Record the unmapped call.

### H15. Options GPUI does not know are ignored

`D/selectors.ts:173-218`, `D/gpuiExpect.ts:177-182`

- `getByRole` ignores `includeHidden` (used twice), `pressed` and `level`. `expanded: false` and `selected: false` match marks with no such
  state at all. `toBeInViewport` ignores `ratio`. A wrong element then satisfies the claim.
- `D/style.ts:39` answers any `border-<side>-color` with the one border colour. 9 uses name a side; a border on the wrong side passes.
- Fix: throw on an unknown option. Match `false` only when the state is present. Have the mark carry sides, or refuse the side names.

### H16. `expect.poll` retries a callback that throws

`D/gpuiExpect.ts:313-342`

- Playwright 1.64.1 runs the callback outside its retry `try` and rejects at once. On GPUI a throw is retried, so a poll that throws first
  passes there and fails on web. `configure({ timeout })` does not reach `poll` either.
- Fix: await `actual()` outside the retried part. Take the configured timeout.

### H17. In-page helpers differ on GPUI without saying so

`D/realm.ts:101-105`, `packages/workbench/src/testing/ui/webOnly.ts:24-68`

- `addMockScript(page, fn)` with no argument evaluates the function and never calls it: the mock is missing in silence. Both callers of today
  are safe.
- `appNow` returns the test process time, not the session's virtual wall time. Specs build run ages from it after time was advanced.
- `recordClipboard` does nothing, so a second call does not reset. `lastClipboardWrite` then returns the earlier copy, and a copy that
  no longer works passes when both texts are equal.
- Fix: call any function. Give the driver `now()` and a clipboard reset.

### H18. Every passing GPUI assertion builds its failure text

`D/gpuiExpect.ts:58-62`

- `describeMiss` prints a tree excerpt before the result is known. Cost grows with the tree and about 2,300 tests, for text nobody reads.
- Fix: build it inside `message()`.

### H19. Two hand-written CSS readers beside a parser already installed

`D/selectors.ts:126-163`, `scripts/checks/specNeutral.ts:29-69`

- `css-select` 6 parses with `css-what`. `checkSelector`, `splitTopLevel` and `cssNames` read the same grammar with regular expressions,
  each with its own gaps (H2, H6).
- Fix: parse with `css-what` in one module, after the split at `>>`; both callers read its tokens. It also gives the H2 check.

### H20. Small repeats

- `packages/workbench/src/testing/ui/fixtures.ts:75,114`: file slug built twice.
- `packages/workbench/src/testing/ui/scenarios/automationsRuns.ts:105-107`: local `installClipboardSpy` only calls `recordClipboard`.
- `apps/kira-space/tests/ui/studio/support/grid.ts:63`, `spikeGrid.ts:201`, `proof.ts:203`: raw `.slick-*` in a helper default or
  constant, with a `part()` for it. These throw on GPUI, never pass by mistake.
- Fix: one slug function; drop the wrapper; use `part()`.

## By dimension

- **Architecture, security:** H5, H6, H7. No security finding. The host starts without a shell, the mock realm runs repo code only, no
  credential is read.
- **Correctness:** H1 to H4, H8 to H17.
- **Performance:** H18 only. N28 takes 2.6 s inside `lint:rules`, accepted.
- **Duplication:** H19, H20. Call matching, clipboard recording, ratchet and host process have one owner each. Checked with
  `primitives.md`, `families.ts` and five `codegraph_explore` searches (clipboard, matcher, line protocol, ratchet, CSS and clock).
  No parallel feature found.

## Checked, no finding

- Web matching after the split: snapshots, cursors, hold and release credits, responders, wildcards give the old answers.
- Slick-grid fix `dbcfcd4ac`: waits for the header rebuild and keeps the width claim.
- N28 baseline follows the house ratchet, with no `HEAD` check, like the other baselines.
- GPUI matchers: strict mode, absent element fails both directions, list order and length, unsupported matchers throw, negated too.
- GPUI click: hit test, covered and disabled refused. Misses, panics, log lines and raw text fail at teardown unless drained (H6).
