# P812 judge tune: G1 recall miss analysis

Input: `bun run dup:sweep --score` at `cb4a058e9` (end-to-end 19/39, bar 28; rejected agreement
39/42). Per miss: judge line (`testdata/sweep/verdicts/J00*.jsonl`), refute line, P807 ledger
entry (`testdata/ledger.json`: reason, design, refute), member source (codegraph plus spot reads).

Classes: (a) judge wrong, real merge dismissed; (b) P807 over-confirmed, judge right; (c) scoring,
generation or bar artifact (no correct verdict on the generated cluster could score, or the judge
was right and a bar dropped it).

## 1. Per candidate (20 misses)

| Candidate | P807 | Judge | Class | Why |
|---|---|---|---|---|
| C-413eaeca | merge-partial 8 | not-duplicate | a | `TestDbMcpTableAllowList` seeds via raw `sql.Open`/`db.Exec` (tables_test.go:19-32) that `f.execSQL` already does; bypass test uses it. Block visible in card. Judge compared whole tests. |
| C-5afed03b | merge-partial 10 | not-duplicate | a | Refusal loop plus `s3cret`/queue/notes checks verbatim in kept_params_test.go:200-227 and query_select_test.go:326-349. Judge saw a 9-test cluster, judged tests as wholes; first span partly elided. |
| C-8edc41d0 | merge-partial 29 | not-duplicate | a | `TestGitGraphPlane` held-stream credit block (graph_plane_test.go:58-69) asserts what `TestGraphStreamCreditBackpressure` (graphstream_test.go:96-127) asserts. Block sits in elided middle (function 15-141). Judge called backpressure a distinct property. |
| C-aa80467e | merge-partial 10 | not-duplicate | a | Credential-remote setup verbatim (credential_routes_test.go:63-70, matrix_test.go:428-434, visible) plus same retry loop (113-124, 452-463, elided). Judge: "setup already shares slowFetch…". |
| C-f8d6dac3 | merge-partial 28 | not-duplicate | a | Rule setter exists three times (cliFixture.setRules, closures in TestExecKube:38, TestExecTool:253/575), plus twin `*Args` readers. Closures elided inside 100+ line tests. Judge compared subtest names. |
| C-fa8053eb | merge-partial 9 | not-duplicate | a | Review half of `TestDbMcpQuerySelectMasked` (304-312) asserted verbatim by `TestE2EDbSelectChain` (101-115). Judge saw it, kept it citing split-e2e rule; deleting the non-e2e half leaves the e2e intact, so the rule does not apply. |
| C-276dff46 | merge-partial 1 | not-duplicate | b | Adopt `useInlineEdit` in SecretCellInput; refute: net ~1, adds public API to a 14-caller composable. |
| C-32062aa5 | merge-partial 1 | not-duplicate | b | Net 1; refute "gain is marginal". |
| C-391d6836 | merge 2 | not-duplicate | b | Refute: new `shellBoxWith` adds ~5, removes 3: net negative. |
| C-7350068b | merge-partial 2 | not-duplicate | b | Refute: net ~2; real saving only at 17 sites the design leaves out. Judge's "generic patcher moves field name to call site" matches. |
| C-92207c83 | merge 2 | not-duplicate | b | Refute: net 0 to 4. |
| C-ade71bbe | merge-partial 5 | intentional | b | Conf 0.5, refute weakened ("leak latent, not live"); judge saw the 2-line idiom and judged residue too small. Its `intentional` reason (one store per concern) is misapplied; verdict outcome right. |
| C-cbdd9992 | merge-partial 12 | not-duplicate | b | Conf 0.45; refute: `strconv.Quote` vs `ShellQuote` differ on newlines, merge changes op-row and approval text. Judge's "different quoting contracts" holds. |
| C-d1d4a6a0 | merge-partial 4 | not-duplicate | b | Conf 0.35; refute: table plus two hooks cost ≈ skeleton saved (3-5, not 12). |
| C-9f777bae | merge-partial 10 | near-dup, confirmed | c | Judge found P807's fix (testxWaitResponse onto `testx.WaitUntil`) plus an unrelated real dup. P807 changes 1 key of 3; `holds` needs 2 keys in `merge`: unscorable by a correct verdict. |
| C-fdd220c5 | merge-partial 20 | near-dup, refute weakened 0.45 | c | Judge found the checked-out-elsewhere overlap (same as P807). Refute dropped confidence to 0.45, under the P812-only floor 0.5 (§3.5); P807's bar (`isGateCluster`) has no floor. |
| C-785c9cb6 | merge-partial 4 | not-duplicate | c | Merge is `cancelOp` onto `callTool`; `cancelOp` is in no cluster. Generated cluster S-11c18960 holds `browseTable`+`browseCall`, the pair P807 keeps. Judge right on that cluster. |
| C-d4af29e7 | merge-partial 22 | not-duplicate | c | Merge is `useAdeLayoutStore` into `useLayoutStore`; cluster S-ac94fae0 holds `useAdeLayoutStore`+`useModeStore` (P807 keep) and only `patchLayout` of layout. A correct merge {adeLayout, patchLayout} holds 1 key. |
| C-11fa8ca8 | delete 4 | none | c | Not generated (caller rule, by design, §1.5). |
| C-739c8de6 | use-library 21 | none | c | Not generated (cosine < 0.90, `families.ts` ratchet, §1.5). |

Counts: (a) 6, (b) 8, (c) 6 (2 bar/scorer, 2 false generation hits, 2 known generation misses).

Root cause of (a): judge decides on members as wholes. P807 `merge-partial` mostly means a shared
block inside members that differ as wholes (setup, assertion loop, subsumed assertions), not a
member subset. Prompt's only partial notion is "mergeable subset and outliers". Secondary: 40-line
card cap (`BODY_MAX`, first 30, last 8) hides the block in 4 of 6; P807 read members in full.

The 19 hits were not re-audited for (b).

## 2. Prompt edit (`scripts/dedup/prompts/judge.md`, Rules)

Replace:

```
- Cards in `{{cardsPath}}` hold each member's behaviour line, signature, callers and body. Read a
  member file only when an elided part (`… N lines elided`) matters.
```

with:

```
- Cards in `{{cardsPath}}` hold each member's behaviour line, signature, callers and body. Read a
  member file only when an elided part (`… N lines elided`) matters. It always matters when two or
  more members of one package are elided test functions: read their elided spans before any
  `not-duplicate` or `intentional` verdict, since shared setup and assertion blocks hide there.
```

Replace:

```
- Decide per member: a cluster may hold a mergeable subset and outliers. Put the subset in `merge`,
  the rest in `keep`.
```

with:

```
- Decide per member and per block. A cluster may hold a mergeable subset and outliers: subset in
  `merge`, rest in `keep`. Members that differ as wholes (distinct tests, scenarios, invariants)
  can still share work: a run of 6 or more lines (setup, loop, assertions) that two members repeat
  modulo names and literals; a member that inlines what another member or an existing helper does;
  a test whose assertions another test already makes. Then verdict `near-duplicate-mergeable`,
  action `merge-partial`: extract the block, call the existing helper, or delete the subsumed part.
  `merge` holds every member the change edits; `target.existing` names the existing helper. Cite
  both spans as `file:line-line` in `diffs`.
- Distinct names, scenarios or invariants rule out a whole-member merge only, never a shared block.
  A block extraction whose helper costs about what it saves (`netLines` 3 or less) is
  `not-duplicate`. The split-e2e rule protects the e2e member, not a non-e2e test repeating it.
```

Output section, replace:

```
- `duplicate` and `near-duplicate-mergeable` carry at least 2 keys in `merge` and an `action` other
  than `none`. `intentional` and `not-duplicate` carry action `none` and `netLines` 0.
```

with:

```
- `duplicate` and `near-duplicate-mergeable` carry an `action` other than `none` and at least 2
  keys in `merge`, or 1 key when `target.existing` names a helper outside the cluster that the
  member adopts. `intentional` and `not-duplicate` carry action `none` and `netLines` 0.
```

The 3-line floor applies to block extraction only. A whole-member floor would drop hit C-2d567cee
(S-081a96d8, `sp` onto `ptr`, net 1).

Rejected-agreement risk: 10 of 42 rejected-only clusters hold 2 or more test-entry members
(S-97340346, S-9369124a, S-2d295767, S-5d56ac67, S-d6c80190, S-af20b204, S-38b342ac, S-7e1261d7,
S-d043f1da, S-3739a389); the block rule can flip them. Worst case all 10: 29/42, under bar 30.
Expected 0-4 flips (P807 read those members in full and rejected them; the 6-line, net > 3 and
cited-span conditions plus refute bound it): 35-39/42. Current 3 disagreements (S-7b95b72e,
S-4b396593, S-a5689f46) are whole-member identical helpers, real new finds, unaffected.

Cost: elided reads raise judge slope (G1 measured 1.99 with 3 discards; bar 1.8). Rerun of
J001-J003 measures it.

## 3. Scorer fix (`scripts/dedup/sweep.ts`): yes

1. Changed keys. `recall.json` gains `changed: string[]` per P807 confirmed candidate: the resolved
   keys its decision edits. `merge`, `delete`, `use-library`: all keys. `merge-partial`: from the
   ledger `reason`/`design`, labelled once by hand (18 candidates), e.g. C-9f777bae
   [testxWaitResponse], C-785c9cb6 [cancelOp, callTool], C-d4af29e7 [useAdeLayoutStore,
   useLayoutStore], C-413eaeca [TestDbMcpTableAllowList], C-8edc41d0 [TestGitGraphPlane,
   TestGraphStreamCreditBackpressure].
2. `scoreCommand` end-to-end: candidate counts when some confirmed cluster's `merge` holds at least
   `min(2, changed.length)` of `changed` (replace `holds(s, e.keys)` at sweep.ts:1728). Same rule for
   the generation hit in `--recall` (cluster members instead of `merge`): drops the false hits
   C-785c9cb6 and C-d4af29e7, honest generation recall 35/39.
3. Bar parity: score recall with P807's bar, no confidence floor (`finalOf` minus
   `confidence >= 0.5`), and print floor-on recall beside it. Ledger keeps the floor.
4. Checker: `judgeLineProblems` (sweep.ts:1339) accepts `merge.length === 1` when `target.existing`
   is a string not among the cluster's members; matches the prompt's output rule.

## 4. Honest recall

Of 39: 8 are (b) (net ≤ 2 or refute-weakened, conf ≤ 0.5, or behaviour change); 4 are unreachable
by generation (C-11fa8ca8, C-739c8de6 by design; C-785c9cb6, C-d4af29e7 false hits). Genuine
P807 confirmed: 31. Reachable: 27.

Expected after prompt plus scorer fix: 19 + 2 scorer (C-9f777bae, C-fdd220c5) + 4 to 6 of (a)
(5 had P807 refute upheld) = 25-27.

- Against 39 with bar 28: still fails (0.64-0.69). Bar counts 8 over-confirmed and 4 ungenerable.
- Against 31 genuine: 0.81-0.87, bar 0.70 = 22: passes. Today 19/31 = 0.61 fails, so the prompt
  fix is still needed.

Recommend: owner re-bases the G1 recall bar on the 31 genuine candidates (≥ 22), drops the 8 (b)
from P813/P814 scope as net ≤ 2 or contested, applies §2 and §3, reruns J001-J003 plus refutes.
