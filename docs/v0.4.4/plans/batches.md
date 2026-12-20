# v0.4.4 batches

Max 3 streams, one worktree each, off the same base. Shared files are additive hunks.

## Batch 1

| Stream | Phase | Branch | Notes |
| --- | --- | --- | --- |
| main | P941 Part 2 | `chapter/v0.4.4` | Needs Part 1 (landed). |
| B | P942 | `stream/p942` | Plan `P942.md`. |
| C | P943 | `stream/p943` | Plan `P943.md`. |

Shared files: `en.json`, `wire.ts`, `taskSessions.ts`, `needsYou.ts`, `AdeTaskCard.vue`,
`AdeMainBranches.vue`, `SPEC.md` rows. Migration numbers: P941 `0149`, P943 `0150`; second to
land renumbers and regenerates schema files.

## Batch 2

P944, P945, P946 run as one sequential stream: all three edit the status cell and card head, and
each depends on the one before.
