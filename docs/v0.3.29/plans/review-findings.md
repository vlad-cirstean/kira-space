# v0.3.29 code review, round 2

Base: `6ac7150bd` (`v0.3.28 (#61)`, `git merge-base HEAD main`, chapter start). Round 1
(`2bf350022`, fixes through `7d6037ce8`) used `6fabfe66b`, the same tree before the rebase onto
`main`. Per the working agreement, round 2 keeps that base. Head: `85c215a9a`.

Scope: P800 Tailwind sweep, P801 deps and SlickGrid 6, P802 comment sweep, P803 jq unification,
round-1 fixes, P805 comment sweep passes 1 and 2, and fixes `5f71f06bd` (wails:ignore), `ef03cccc2`
(visual baseline), `90bdf0fcc` (task card edge), `867cdc0d4`/`85c215a9a` (guards N22, N23).

Dimensions: (1) architecture, maintainability, security; (2) functional correctness; (3)
performance. Findings only; no fixes.

## Checks run

- P805 non-comment proof from P805 start `fae2c2a5c`:
  - `gotok.bin`: 1959 Go files, 0 problems.
  - `p805-proof.ts`: 4177 files, 27 flagged, all explained:
    - `taskGrid.ts`: the `90bdf0fcc` fix.
    - `check-conventions.ts` and its spec: guards N22 and N23.
    - `release.yml`, `release-retention.yml`: only shell comments inside `run:` blocks changed.
    - `internal/sqlitex/load.go`: false positive, prose mentions `//go:embed`.
    - `.sql` files and one `.png`: no proof rule; checked by hand below.
- Machine-read comments, base vs HEAD, every modified file, counted per file. Patterns: `//go:`,
  `wails:`, `nolint`, `lint:ignore`, `@ts-`, `biome-ignore`, `Kept CSS:`, `conventions-allow`,
  `shellcheck`, `kira-install-contract`, `Code generated`/`DO NOT EDIT`, Go `// Output:`,
  `Deprecated:`, `kira:foreign-keys off`.
  - No directive lost. `wails:ignore`/`internal`/`inject` lines are byte-identical to base.
  - Two `biome-ignore` lines left `slickTheme.css` together with the rules they covered
    (`a6ae7e654`); `biome check` is clean.
  - Other count changes are prose mentions of `kira:` event names, not directives.
- SQL: 39 `.sql` files changed. Outside the new `0122`, every changed line is a `--` comment.
  - Quote and `;` counts match base, except two seeds that each lost one apostrophe in a comment
    (`§5b's`, `P34 D28's`).
  - No migration checksum or hash exists: `sqlitex.Migrate` tracks `schema_version` only.
  - The one machine-read migration comment, the first-line `-- kira:foreign-keys off` marker
    (`sqlitex.ForeignKeysOffMarker`), is unchanged in `0093` and `0113`.
- `go run ./apps/kira-space/tools/gendoctypes --check`: no drift. The plist `kira:doctypes`
  markers are intact.
- `bun scripts/check-conventions.ts`: N1-N23 green in about 1 s.
- Sampled about 30 iter2 files with the largest net cuts (`5f71f06bd..HEAD`). Examples:
  `llmprompts/registry.go`, `check-theme-classes.sh`, `preflight/types.ts`, `ade/sandbox.go`,
  `docker/bound.go`, `fileservice.go`, `terminal/bound.go`, `agentapi/kept.go`,
  `bridge/gitservice.go`, `ade/runs.go`, `configsync/service.go`.
  - Also scanned every chapter hunk where a removed comment held a security, race or deadlock
    keyword that the replacement lacks (507 hunks; the serious ones were read).
  - Most cuts keep the why. Lock-discipline notes (`mu is held`, `never under the lock`) mostly
    survive in shorter form.
  - The losses are listed below.

## Findings

### Dimension 1: architecture, maintainability, security

**R2-F1** (Medium): the secrets cipher lost its security-model comments, and one comment that
remains now misleads.

- Where:
  - `internal/secrets/cipher.go:22-24`: `insecureKeyMaterial`.
  - `cipher.go:37`: `NewInsecure`.
  - `cipher.go:74-77`: `Encrypt`.
  - `cipher.go:97`: inside `Decrypt`.
  - `internal/secrets/scope.go:36`: `aad`.
- Evidence (base `6ac7150bd` vs HEAD):
  - `insecureKeyMaterial`: the claim is gone: a deliberate hardcoded key, obfuscation not
    encryption, the same model as Chromium `basic_text`. Only its supporting clause remains: "A
    file-backed keyring would look more secure than it is...". It now reads as a non sequitur over
    a hardcoded key, which invites a "fix" or a scanner flag with no recorded rationale.
  - `Encrypt`: the doc explained why AAD is bound to a secret *kind*, not a row. Two duplicate
    paths copy a raw ciphertext between rows of the same kind without the cipher:
    `ConnectionsRepo.InsertDuplicateWithSecret` and `VariablesRepo.DuplicateEnvironment`. A
    per-row AAD would break both. `recordHistory` re-seals under `ScopeVariableHistory` because
    that copy crosses kinds. All of this is gone; only the attacker sentence remains. A maintainer
    "hardening" to per-row AAD would break connection and environment duplication, and nothing
    in the file warns them.
  - `aad`: the domain-separation reason is gone: a prefixed AAD keeps a v3 ciphertext from
    authenticating under a future `kira:v4:`.
  - `NewInsecure`: the test-only constraint is gone: it never reads the OS keychain, which blocks
    on a CI runner prompt.
  - `cipher.go:97`: id stripping left a subjectless fragment: "retires the plaintext passthrough:
    a non-enveloped value is an error".
- Suggested fix: restore those four whys from base in the W1 security-model form (S4 kind, ledger
  entry allowed). Give line 97 a subject, for example "No plaintext passthrough: ...".

**R2-F2** (Medium): security and protocol whys lost in other security-sensitive code.

- Where and what is gone (base vs HEAD):
  - `apps/kira-space/internal/adapters/errors.go:237`, `scanQuote`:
    - Why a backslash is not an escape outside Postgres `E'...'`: standard-conforming strings, a
      dialect-blind scanner.
    - What goes wrong if it is: the `E'\' -- '` case hides a real `;` and a second statement from
      `ClassifySQL` and `AssertNoTransactionEscalation`. This was a past HIGH security finding.
    - That `quoteHasBackslash` is the fail-closed backstop.
    - Kept: "Backslash escapes only in Postgres E'...'". A maintainer adding MySQL-style backslash
      handling has no warning that it reopens statement smuggling.
  - `apps/kira-space/internal/adapters/s3/mutate.go:111`, `preservedAttributes`: the SSE note is
    gone. Without it, an edit silently re-encrypts an SSE-KMS object under the bucket default, so
    reading it no longer needs `kms:Decrypt`. The comment no longer says why the SSE fields must
    stay, so pruning "unneeded" attributes reintroduces a security downgrade.
  - `apps/kira-space/internal/dbmcp/http.go:146`: gone is why `WriteTimeout`/`ReadTimeout` stay
    unset: Streamable HTTP holds long-lived server-to-client streams. Adding a `WriteTimeout`
    "for symmetry" would cut agent streams.
  - `apps/kira-space/internal/dbmcp/query_select.go:20`, P803's filter security model:
    - Lost: select and keep run *after* masking and column review and read only the *masked*
      render.
    - Lost: the statement is literal agent text, so the user approves exactly what runs.
    - Kept: "read only the rendered result". "Masked" is the invariant that keeps jq from seeing
      raw cells; `TestDbMcpQuerySelectMasked` guards it, but the code comment no longer states it.
  - `apps/kira-space/internal/adapters/mongo/client.go:76`, `tlsConfigForSslmode`: the reason
    `require` verifies is gone: unverified accepts any certificate, an attacker's included, with
    no UI sign. Redis kept a short form; Mongo and Kafka (`kafka/client.go`, `resolveTLSOpt`) did
    not.
- Failure scenario: each comment guarded a decision that looks wrong or arbitrary without it. A
  later cleanup "simplifies" it and silently reopens a closed security hole.
- Suggested fix: restore each why in one or two sentences (S4 "security model" kind, ledger
  entry). Recovery source is `4af2c4f99` (PRE802) or the base.

**R2-F3** (Low): operational and concurrency whys lost outside security code.

- `.github/workflows/release.yml`:
  - Above `workflow_dispatch:` (line 7): gone is why dispatch exists. `release-on-merge.yml`
    dispatches it because a tag created with `GITHUB_TOKEN` starts no workflow. Without it,
    dispatch looks redundant next to the tag trigger, and removing it stops every release.
  - Line 157: gone is that a rerun of failed jobs reuses `tag`'s outputs.
  - Line 329: gone is why the install step needs no retry: release index plus github.com, never
    the REST API.
  - Also gone: the setup-action and verify-packaging notes.
- `scripts/demo-dbs/docker-compose.yml:41,62,112,141`:
  - Lost: connection URLs and why hosts use 3307/8124 (collision with mariadb and the container
    port).
  - Lost at `kafka`: the upstream workaround: `apache/kafka`'s listener never opens under plain
    Compose, so it stays on `confluentinc/cp-kafka`. A dep bump to `apache/kafka` would break the
    demo stack with no hint why.
- `apps/kira-space/internal/configsync/service.go:127-128,174,214`: every lock note on `Service`
  is gone:
  - `opMu` serializes everything that reads or writes config files and `.sync`.
  - `mu` guards the fields below and is held briefly.
  - `refreshMu` guards the coalescing flags.
  - `load` and `statusLocked` run with `mu` held.
  - `refreshRun` is a field so a test can count passes.
  - Most other packages kept these notes in shorter form; this file lost all of them.
- `internal/terminal/bound.go:93`, `WriteArgs.Data`: gone is why it is base64: keystrokes are not
  always valid UTF-8 (paste, Alt-meta, mouse reports).
- Suggested fix: restore these as one-line whys. The release.yml dispatch reason and the cp-kafka
  workaround matter most.

**R2-F4** (Low): garbled or inaccurate comment text left by the sweeps.

- `packages/db-fixtures/fixtures/0010_clickhouse_seed.sql:177-178`: "unlike SQLite's own gap /
  -- — this is the row definition.ts's ...". A stripped id left a dangling dash clause. N22 skips
  `.sql`, so no guard sees it.
- `packages/git-core/src/preflight/types.ts:46`, `rebaseMerges`: "whose key holds `merges`".
  `gitpreflight/pull.go:85` also accepts `m`; the old text said "`merges` or `m`".
- `apps/kira-space/internal/storage/migrations/0108_p751_drop_issue_tracker.sql:1`: "Acli" is the
  `acli` CLI name, capitalised by the id strip. The agreement says never to touch CLI names; line 2
  still writes `acli`.
- `internal/secrets/cipher.go:97`: see R2-F1.
- `apps/kira-space/internal/adapters/kafka/client.go:22-24`: `resolveTLSOpt` now carries
  `connect`'s doc ("connect: kgo.NewClient, a bounded Ping ..."), and `connect` (line 87) has none.
  - Base had both docs fused into one block above `resolveTLSOpt`.
  - The sweep kept `connect`'s half and dropped `resolveTLSOpt`'s own (TLS verifies by default,
    `verify-none`/`insecure` opt out; see R2-F2).
- Suggested fix: reword the four lines. Move the `connect` sentence above `func connect` and give
  `resolveTLSOpt` its own one-line doc.

**R2-F5** (Low): guard docs lag the guard code.

- `scripts/check-conventions.ts:1-51`: the header says "N1-N23" but describes only up to N22. N23
  (comment line over 100 columns, tab width 4; URL, single-token and directive lines exempt;
  `conventions-allow N23:` marker) is undocumented there.
- `docs/ARCHITECTURE.md:1367` (N21): the file-type list ends at "shell and YAML". Since
  `c7205195e`, N21 also scans `.sql` and flags review or decision ids (`I2-28`, `T2-5`, `OQ-n`).
  The `conventions-allow N21: reason` escape is also undocumented there.
- Failure scenario: an author hitting N21 in a `.sql` file or on `P99` finds no documented escape.
- Suggested fix: add N23 to the header block and update the N21 bullet.

Dimension 1, other areas, nothing real:

- P800 and P801 were reviewed in round 1; nothing since touches them except comments, proven
  token-equal above.
- `5f71f06bd`: the directive matches base byte for byte.
- `90bdf0fcc` is a token swap (`--band-ink` to `--band`). Both are set by `bandStyle`, which both
  call sites (`AdeTaskCard.vue`, `AdeDayBand.vue`) apply.

### Dimension 2: functional correctness

Nothing real.

- Round-1 fixes are correct:
  - `2553cc0d0` holds `Raw` for keep-only review. `TestDbMcpQuerySelectKeepOnlyReview` covers it.
  - `7bf18c45c`, `queryInputOf`: `SelectInput` decodes with `UseNumber`, so the `rowCount`
    `json.Number` branch is the live one. `SelectParsed` is `Select` minus the parse.
- `ef03cccc2` rebaselined a visual whose `resultScrollLeft: 60` no longer scrolls. Horizontal
  restore is still asserted in `tests/ui/studio/proof-window.spec.ts:275,316`, so no coverage is
  lost.
- Guards N22 and N23 are green on the tree and covered by spec blocks.
- Comment-only proofs show no behaviour change in P805.

### Dimension 3: performance and resource efficiency

Nothing real.

- `runGate` (`execcmd/selectq.go`, `7bf18c45c`) serialises every jq run process-wide.
  - Each holder is bounded by the 2 s `selectTimeout`.
  - Waiters honour `ctx`.
  - No path nests a second `runValues` inside a first, so it cannot deadlock.
  - Queueing under concurrent agents is the accepted cost of an accurate heap watchdog.
- N21-N23 read every tracked file, but the whole guard runs in about 1 s.

## Count

5 findings: R2-F1 Medium, R2-F2 Medium, R2-F3 Low, R2-F4 Low, R2-F5 Low.
