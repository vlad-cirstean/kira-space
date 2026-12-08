# v0.3.30 code review R5 findings

Base `412670a0ccfdd75564a5857624125aaa58a28cb1` (last R1-R4 fixer commit, R4 `412670a0c`; findings
doc dropped at `beeea5310`). Head `fe2b2c8cdbafa135142be6d5d393c5f7add6a1b0`. `git diff 412670a0c..HEAD`:
132 commits, P825 plan/findings, `a6a938991` (model edit keys by platform), visual baselines, P826-P837.

Counts: 0 high, 0 medium, 1 low.

## Checked, nothing found

Product code, parity with before-state:

- `configfs.FileView`/`View`/`ViewOf` adoption (scripts, agentcfg, repocfg, connfiles, apifiles).
  Bad-name scripts file stays read-only: `Folder.Read` checks `Name` regex, scripts regex equals
  `StemOf`'s `idRE`. agentcfg `Path` unchanged (`entryFor` joins `Dir`). repocfg hash/text only when
  editable, as before. connfiles/apifiles: read error now read-only view instead of error (P827 intent);
  `ConfigFileDialog` hides tabs and form when not editable, so no form save writes U+FFFD text.
  `agentctx.View` stays a sixth copy: P827 plan scopes it out by name.
- `AdeAgentFilePane`: same testids, copy keys, layout; settings last-good hint now its own key; size
  key moved, no stale reference. Over-cap save, Ctrl+S and overwrite blocked (P826 intent).
- `changedLeaves`/`valuesEqual`: SettingsShell same logic. RepoSettingsDialog: draft drops
  `prepareScript` only, matching `RepoSettingsPatch`; array compare element-wise; `toRaw` patch
  safe since `baseCandidates` setter assigns a fresh array.
- `keptvars.SortPairs`, `apivars.ReplacerPairs`, `agentapi.newMask`: stable longest-first sort as
  old `mergedReplacer`; Rendered before derived on ties; bridge `apivars.Replacer` now also masks
  JSON and base64 spellings (P829 intent, over-mask only). `6*maxLen` truncation guard still covers
  longest spelling.
- `github.execRunner` on `procgroup.RunSession`: timeout `DeadlineExceeded`, cancel `ctx.Err()`,
  exit code as before; `Setsid` keeps pgid = pid for group kill; no group kill on `Incomplete` is
  P831's recorded decision.
- Slick hosts: `baseKiraGridOptions` values equal both old option sets; console grid now explicit
  init after subscriptions (as data grid), restore reseeds velocity tracker; teardown order kept.
- `modelEditKeys` `MAC_KEYS`: real macOS unchanged.

Test refactors: `connectFirst`, `connectAndExpand`, `newConnectionControl`, `connectAndExpandControl`,
`readSnapshot`, `savedHttpRequest`, `customScript`, `setupDocker` options, `stateOnFake` reproduce
the removed inline code (assertion count drops per file are the folded visible/status-dot pair).
Restore policy wait widened only in `TestRestoreWaitingPolicy`. Dead code: none found. `lint:dup`
within baseline at HEAD (run).

## Dimension 1: architecture, structure, maintainability, security

Nothing found.

## Dimension 2: functional correctness and business logic

### R5-1 (low): ms-gate self-check no longer validates the assertion it guards

- File: `apps/kira-space/tests/ui/studio/slick-grid.spec.ts:744` (self-check), `:704-713` (guarded
  assertion).
- Defect: `7d4be0701` moved the self-check (chase frame gate off, expect a doubled frame) from wheel
  input to `pacedScroll` in-page scroll, because "CDP wheel ticks ... a doubled frame is not
  guaranteed through them" (`:636-637`). The guarded assertion `doubledFramesDuringScroll(fixedFrames)
  == []` still runs only on `flingFromRest` wheel input plus `jumpFromRest`. Self-check now proves the
  harness sees doubles under paced scroll, never under the input the guarded half uses.
- Failure scenario: a change breaks the chase frame gate. Under wheel flings the doubled frame, by the
  commit's own reasoning, may not occur; `fixedFrames` has no doubles, `:713` passes, self-check at
  `:752` passes on paced scroll. Regression ships green.
- Fix: run `pacedScroll(viewport)` in the gate-on trace too (before `:707` stop, or its own trace) and
  assert `doubledFramesDuringScroll` empty on it, so both halves share the input.

## Dimension 3: performance and resource efficiency

Nothing found.
