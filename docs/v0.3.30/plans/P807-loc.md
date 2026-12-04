# P807 LOC baseline

Base `4eb229a965008ebd6ae5a5c08922d32dc74d9368`. Written by `bun scripts/dedup/loc.ts`; do not edit by hand.

## Totals by class and language

| Class | Lang | Files | Lines | Code | Comment | Blank |
|-------|------|------:|------:|-----:|--------:|------:|
| prod | astro | 23 | 1,113 | 1,059 | 2 | 52 |
| prod | css | 17 | 1,548 | 1,133 | 286 | 129 |
| prod | go | 1,273 | 225,115 | 188,144 | 17,090 | 19,881 |
| prod | html | 2 | 35 | 35 | 0 | 0 |
| prod | json | 32 | 1,263 | 1,223 | 40 | 0 |
| prod | lua | 1 | 66 | 47 | 9 | 10 |
| prod | mod | 1 | 178 | 174 | 0 | 4 |
| prod | proto | 2 | 196 | 129 | 40 | 27 |
| prod | shell | 36 | 3,992 | 3,275 | 337 | 380 |
| prod | sql | 42 | 3,458 | 2,847 | 335 | 276 |
| prod | toml | 1 | 5 | 4 | 0 | 1 |
| prod | ts | 1,022 | 114,604 | 94,561 | 10,988 | 9,055 |
| prod | vue | 816 | 96,608 | 87,260 | 3,397 | 5,951 |
| prod | yaml | 14 | 2,104 | 1,873 | 111 | 120 |
| **prod** | all | 3,282 | 450,285 | 381,764 | 32,635 | 35,886 |
| test | css | 1 | 5 | 4 | 1 | 0 |
| test | go | 1,043 | 182,835 | 162,268 | 5,420 | 15,147 |
| test | json | 1 | 33 | 33 | 0 | 0 |
| test | mod | 1 | 151 | 147 | 0 | 4 |
| test | other | 1 | 16 | 15 | 1 | 0 |
| test | proto | 2 | 40 | 31 | 4 | 5 |
| test | sql | 6 | 2,551 | 1,897 | 375 | 279 |
| test | ts | 868 | 149,990 | 134,162 | 3,021 | 12,807 |
| test | yaml | 15 | 333 | 327 | 6 | 0 |
| **test** | all | 1,938 | 335,954 | 298,884 | 8,828 | 28,242 |
| generated | go | 32 | 5,010 | 4,358 | 95 | 557 |
| generated | ts | 33 | 2,626 | 2,024 | 75 | 527 |
| **generated** | all | 65 | 7,636 | 6,382 | 170 | 1,084 |
| docs | css | 1 | 229 | 177 | 36 | 16 |
| docs | html | 48 | 10,261 | 8,910 | 776 | 575 |
| docs | json | 1 | 36 | 31 | 0 | 5 |
| docs | other | 81 | 21,525 | 18,070 | 303 | 3,152 |
| docs | ts | 1 | 114 | 101 | 7 | 6 |
| **docs** | all | 132 | 32,165 | 27,289 | 1,122 | 3,754 |
| data | json | 562 | 86,022 | 86,022 | 0 | 0 |
| data | other | 79 | 81,851 | 68,632 | 63 | 13,156 |
| **data** | all | 641 | 167,873 | 154,654 | 63 | 13,156 |
| other | other | 2 | 201 | 141 | 9 | 51 |
| **other** | all | 2 | 201 | 141 | 9 | 51 |

## Top 30 prod areas by lines

| Area | Files | Lines | Code | Comment | Blank |
|------|------:|------:|-----:|--------:|------:|
| `apps/kira-space/frontend/src` | 942 | 121,990 | 105,934 | 7,919 | 8,137 |
| `apps/kira-space/internal/ade` | 93 | 28,243 | 24,995 | 1,341 | 1,907 |
| `apps/kira-space/internal/adapters` | 155 | 27,997 | 23,159 | 2,336 | 2,502 |
| `packages/workbench` | 272 | 23,754 | 20,431 | 1,542 | 1,781 |
| `packages/git-ui` | 131 | 19,595 | 16,421 | 1,599 | 1,575 |
| `apps/kira-space/internal/storage` | 120 | 15,752 | 13,084 | 1,296 | 1,372 |
| `apps/kira-space/internal/bridge` | 88 | 13,840 | 11,026 | 1,227 | 1,587 |
| `apps/kira-space/internal/dbmcp` | 42 | 10,128 | 8,337 | 965 | 826 |
| `apps/kira-space/internal/gitsession` | 32 | 9,333 | 7,623 | 831 | 879 |
| `packages/theme` | 225 | 8,172 | 6,908 | 487 | 777 |
| `packages/shared` | 64 | 7,659 | 6,205 | 756 | 698 |
| `scripts` | 35 | 6,598 | 5,641 | 453 | 504 |
| `packages/docker-ui` | 53 | 6,577 | 6,051 | 69 | 457 |
| `internal/harness` | 54 | 6,057 | 4,867 | 602 | 588 |
| `apps/kira-space/internal/execcmd` | 21 | 5,982 | 5,177 | 361 | 444 |
| `internal/docker` | 16 | 4,765 | 4,208 | 143 | 414 |
| `apps/kira-space/internal/apifiles` | 16 | 4,320 | 3,810 | 191 | 319 |
| `apps/kira-space/internal/gitclient` | 27 | 4,314 | 3,369 | 504 | 441 |
| `packages/git-core` | 37 | 4,148 | 3,046 | 730 | 372 |
| `internal/scriptruns` | 19 | 4,069 | 3,525 | 219 | 325 |
| `apps/kira-space/internal/adeflow` | 11 | 3,873 | 3,457 | 153 | 263 |
| `apps/kira-space/internal/taskfiles` | 16 | 3,813 | 3,317 | 216 | 280 |
| `apps/kira-space/internal/githost` | 30 | 3,605 | 2,931 | 302 | 372 |
| `apps/kira-space/internal/configsync` | 13 | 3,522 | 3,085 | 177 | 260 |
| `internal/agentport` | 16 | 3,323 | 2,969 | 118 | 236 |
| `apps/kira-space/frontend/mobile` | 39 | 3,087 | 2,826 | 64 | 197 |
| `apps/kira-space/internal/gitrpc` | 17 | 3,041 | 2,528 | 240 | 273 |
| `scripts/dedup` | 14 | 3,031 | 2,702 | 125 | 204 |
| `scripts/demo-dbs` | 17 | 2,948 | 2,451 | 312 | 185 |
| `packages/api-core` | 25 | 2,913 | 2,333 | 379 | 201 |

## Method

Classes come from `scripts/dedup/files.ts`. Area: first 4 path segments under `apps/`, else the first 2.
Lines count newline-terminated lines plus an unterminated last line.
Comment-only: `commentText` from `scripts/check-conventions.ts` (`//`, `/*`, `*`, `<!--`, `#` for
shell, YAML and toml, `--` for SQL and Lua). A trailing comment after code stays code.
Block-comment inner lines without a leading `*` count as code.
