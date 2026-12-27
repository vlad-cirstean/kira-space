# P971 review, third delta

- Base `bbb5f09b90`, tip `9b88d546ed`: P969 Part 2 CI changes and P970 part (b). Findings commit
  `417e929ecf` excluded.
- Method: diff and source read, one-hop callers, `codegraph_explore` (5 calls), `git grep`. No build,
  lint or test run. Findings of `review-p971-delta2.md` not repeated.
- Counts: High 0, Medium 0, Low 6.

## Findings

### L1. UI guard messages still name helpers that are gone

- `scripts/check-ui-primitives.sh:120` (U77) and `:124` (U81) say "use fireAndForget". `:125` (U82)
  says "use shortSha". `:79` (U28) says "a form option is a Checkbox". No `.ts` or `.vue` file
  defines any of the three. `docs/architecture/ui-conventions.md:187` names `shortSha` too.
- Scenario: phone developer trips the guard, is told to use a helper that does not exist. P970 part
  (b) says its messages no longer point at missing components.
- Same spot, older: violation output takes the message by id with `head -1`, so second rows of U28,
  U80 and U82 print the first row's text. An `h-11` in `frontend/mobile` reports the sha message.
- Fix: name a live route or drop the hint, in guard and doc. Give second rows their own id.

### L2. `AskItem` outlived its only outside user

- `apps/kira-space/frontend/src/ade/v2/board/needsYou.ts:169-174`. Deleted `askOpener.ts` was the
  only other file using the type. `usePhoneBoard.ts:210` calls `isAsk` as a plain test.
- Scenario: comment "the kind whose chip opens its session" is false, the phone chip is plain now.
  Reader looks for an opener that is gone.
- Fix: drop the type, return `boolean`, correct the comment.

### L3. `mobile.md` names the wrong embed owner

- `docs/architecture/mobile.md:49` says "embedded by main.go". Embed is
  `apps/kira-space/frontend/mobileassets.go:9`.
- Fix: name `mobileassets.go`.

### L4. Pages shot key misses the phone build config

- `.github/workflows/pages.yml:24`. Key covers `frontend/mobile/**` and `frontend/src/**`, not
  `frontend/vite.mobile.config.ts`, `frontend/tsconfig*.json` or `frontend/package.json`. Predates
  the base.
- Scenario: commit changes only the Vite config (alias, define, plugin) and the page looks different.
  Key hits exactly, Pages publishes old phone shots.
- Fix: add those files to the key.

### L5. Architecture docs still name deleted web UI

- `docs/architecture/ade-board.md:94`: `AdeReviewActions`, `AdeReviewSubmitDialog`. Owners now
  `kira-review-window/src/review/actions.rs` and `submit.rs`.
- `docs/architecture/task-files.md:74`: `taskMenuModel`.
- `docs/architecture/testing.md:14`: `createTerminalsStore` with `state/orderedWrites.ts`. Terminal
  writes now order through `kira-core` `behaviour/ordered.rs`.
- Scenario: search for the named owner finds nothing, or finds the dead file of L6.
- Fix: name the GPUI owners.

### L6. Two workbench modules have no user but their own spec

- `packages/workbench/src/behaviour/listNavigation.ts` and `packages/workbench/src/state/orderedWrites.ts`.
  Predates the base; found from U47's new message ("the phone app has no key-driven list").
  `P968-web-tests.md:385,393` already names the Rust test covering each spec.
- Scenario: dead code kept alive by its test, run in CI, and taken for a live owner (L5).
- Fix: delete both modules and specs.

## Checked, nothing real found

- Look completeness step: a listed or committed state with no dump fails the step; it never rewrites
  baselines in CI.
- `pr.yml` job names match the required-check list in `docs/PACKAGING.md`. Cargo and Playwright cache
  keys agree across `pr.yml`, `pages.yml`, `cache-warm.yml` and `release.yml`.
- `askOpener` removal leaves no reference. Removed primitives row (event bus) has no user; new owners
  exist. `families.ts` names are right.
- File paths named in changed doc lines exist. `PACKAGING.md` spot checks hold.
- Security, performance, duplication: no finding.
