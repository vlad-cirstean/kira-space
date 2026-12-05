# P807 calibration

Stage C result. Base `4eb229a96`. Opus is the reference. Thresholds: K ≥ 0.70, R ≥ 0.85, L ≥ 0.75, V = 1.
Data: `scripts/dedup/testdata/calibration/round-1.json`, `round-2.json`, `decision.json`.

## Metrics per class

| Class | Slices | Round | Pairs | K | R | L | label equal | V |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| go | S055-S058 | 1 | 819 | .865 | .794 | .541 | .235 | 1 |
| go | S055-S058 | 2 | 830 | .778 | .663 | .759 | .389 | 1 |
| frontend | S013-S015 | 1 | 606 | .917 | .767 | .696 | .304 | 1 |
| frontend | S013-S015 | 2 | 607 | .628 | .477 | .857 | .429 | 1 |
| test | T010-T012 | 1 | 799 | .803 | .768 | .644 | .260 | 1 |
| test | T010-T012 | 2 | 809 | .792 | .673 | .762 | .410 | 1 |

Round 1: K passes, R and L fail in every class. Round 2: L passes in every class. R fails in every
class. K fails for frontend only (.628). No class passes all four.

## Tuner changes (round 1 to 2, commit `740f4a3d5`)

Detail: `scripts/dedup/testdata/calibration/tune-1.md`. Vocabulary 1 to 2.

- Verb `invalidate`, object `pointer` accepted. Aliases: `redact`, `mask` to `filter`; `update`,
  `set`, `inject` to `patch`; `count` to `measure`; `start` to `spawn`; `send` to `write`.
- `map-prod.md`, `map-test.md`: generic decided from body and inputs/outputs, not receiver or file;
  platform twins share a verdict; object is content noun, not carrier type; verb rules for
  predicates, SQL runners, `wrap`/`build`, `encode`/`format`; explicit added-record rule (package-level
  regexes, word sets, lookup maps, small structs); test emphasis (`wait`, `mock.<what>`, `Test*` never
  generic). Worked examples replaced.
- `validate.spec.ts`: out-of-range vocab version now `vocab.version + 1`.

## Decision

`decision.json`: go `opus`, frontend `opus`, test `opus`. No class passes round 2 for Sonnet. Classes
without a calibration slice (shell, YAML, SQL, CSS, astro) follow `go`. Round-2 Opus files are the
final inventory for the 10 calibration slices (`scripts/dedup/testdata/inventory/<slice>.jsonl`,
`model: "opus"`). `validate.ts --unit` is clean on all 10.

## Why metrics moved

Round-2 Opus marked far more symbols generic and added many records, so the reference shifted under
both models. Examples: S058 generic 25 to 49, S056 21 to 42. The new added-record rule and sharper
generic definition made Opus mark more; Sonnet did not follow as far. R and K fell because Opus
generic count rose faster than Sonnet's. L rose because the object and verb rules narrowed
`verb.object` disagreement. L passed; K and R failed. Reference drift limits what the two rounds
compare: round-2 R is recall against a larger Opus set, not a like-for-like drop.

## Token cost per slice

Source: per-agent `agent-*.jsonl` in the workflow dirs (`wf_34e25492-0ad` round 1 rerun,
`wf_0e8d2d35-b8c` round 2). The journals hold no usage; usage is summed from assistant-message
`usage`, de-duplicated by message id. Cell: total / fresh. Total is input + cache creation + cache
read + output. Fresh is input + cache creation + output (cache reads excluded; cached context is
re-read each turn, so total is dominated by it). Round-1 S014 Sonnet is missing: no agent file in
`wf_34e25492-0ad`.

| Slice | Opus r1 | Opus r2 | Sonnet r1 | Sonnet r2 |
| --- | --- | --- | --- | --- |
| S013 | 3,588,505 / 202,348 | 4,219,504 / 246,480 | 3,741,154 / 195,652 | 4,114,791 / 241,006 |
| S014 | 1,865,834 / 144,429 | 2,811,383 / 148,823 | n/a | 1,565,768 / 104,810 |
| S015 | 2,219,689 / 154,168 | 2,785,821 / 177,903 | 2,443,904 / 147,133 | 2,196,847 / 148,235 |
| S055 | 2,168,232 / 144,147 | 2,329,564 / 149,789 | 1,488,016 / 138,596 | 1,630,867 / 147,235 |
| S056 | 3,528,296 / 175,834 | 3,793,580 / 201,050 | 2,662,601 / 203,893 | 2,908,452 / 193,033 |
| S057 | 3,047,922 / 172,448 | 3,045,558 / 178,232 | 3,043,473 / 177,664 | 3,147,533 / 192,237 |
| S058 | 2,201,687 / 146,821 | 1,995,353 / 142,822 | 1,368,585 / 120,006 | 1,537,645 / 142,270 |
| T010 | 3,557,173 / 212,688 | 5,464,349 / 373,749 | 2,842,042 / 180,409 | 2,566,318 / 178,448 |
| T011 | 4,749,276 / 363,036 | 2,523,511 / 190,606 | 2,275,897 / 160,288 | 3,149,623 / 178,121 |
| T012 | 6,011,884 / 248,089 | 5,645,499 / 402,812 | 1,396,557 / 127,975 | 2,059,898 / 156,417 |

Averages per slice:

| Model | Round | Slices | Total | Fresh |
| --- | --- | --- | --- | --- |
| Opus | 1 | 10 | 3,293,850 | 196,401 |
| Opus | 2 | 10 | 3,461,412 | 221,227 |
| Sonnet | 1 | 9 | 2,362,470 | 161,291 |
| Sonnet | 2 | 10 | 2,487,774 | 168,181 |

Opus averages over both rounds: 3,377,631 total, 208,814 fresh. Sonnet costs about 72% of Opus
total per slice.

## Estimate, full run

Plan: all 156 slices mapped with Opus (decision above). Multiplier: 156 / 10 = 15.6 times the
measured round-2 Opus per-slice average (final prompts).

- Wrong: the earlier figures (about 54.0M total, 3.45M fresh) multiplied by 15.6 (156 / 10), the ratio of slice counts, not the slice count.
- Corrected, 156 slices: total 3,461,412 x 156 = about 540M; fresh 221,227 x 156 = about 34.5M.
- Remaining 146 slices by measured class averages (108 prod x 178k, 38 test x 322k): about 31.5M fresh, 496M total.

Calibration slices were picked by path (dbmcp, connections, studio api, dbmcpflow), not sampled at
random, so per-slice size may differ from the other 146. Test slices run heavier: Opus T010 to T012
averaged 4.54M total in round 2 versus 3.00M for go and frontend.

## Caveat

Three Sonnet test-slice mappers (T010 to T012) skimmed `Test*` bodies rather than reading them. Their
Sonnet-side test metrics may understate Sonnet; this does not change the decision, since Sonnet also
failed R on go and frontend, which have no such skim.
