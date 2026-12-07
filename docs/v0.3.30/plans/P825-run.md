# P825 run log

Resume point for `P825.md`. Step 1 done by the Sonnet implementer. Throwaway `/tmp/kira-p825-map` holds
the harness and `p825/` work files; rebuild from this log if it is gone.

## Header

- Base commit (HEAD at step 1): `41961b1618676320bcca4a1e81f26f5237a4fcf9`, branch `chapter/v0.3.30`.
- Throwaway: detached worktree at `d8628d451^` (`0b1229b00`), `node_modules` symlinked from the chapter
  worktree. `git diff --quiet d8628d451^ HEAD -- scripts/dedup/families.ts` exits 0, so no `families.ts` copy.
- CodeGraph index of the chapter worktree synced (`codegraph sync .`, status up to date) before cards.
- Patches applied in the throwaway only (diff in section Patches): `features.ts` reads `P825_TREE` in
  `head()` and `cardsCommand`; `featscan.ts` drops `adapters` from `GO_SKIP`; prompts `survey.md` and
  `feature-judge.md` name the `docs/architecture/` files, require `primitives.md`, extend the forbidden list.

## Smoke and counts

- Cards: `P825_TREE=$W bun scripts/dedup/features.ts --cards --out p825/cards.md` gives 195 go packages,
  204 frontend modules, 158,243 bytes.
- Reference count (`git ls-files '*.go'` minus tests, `dirname | sort -u`, minus `GO_SKIP` regex): 198
  packages. Cards hold 195. The 3 absent dirs hold only generated files (`// Code generated ... DO NOT EDIT`),
  which the scan drops: `apps/kira-space/internal/gitwire`, `apps/kira-space/internal/page/wire`,
  `packages/theme/src/i18n`.
- `calls:` lines in cards: 399 of 399 cards, so the db read works (`loadCalls` on `$W/.codegraph`).
- Adapter cards: 14 (`internal/adapters` plus 13 kind packages). The plan says 16 packages; 13 kinds exist at HEAD.

## Exclusions (section 2.1)

Every row of `docs/architecture/primitives.md` (30 rows) is excluded as guarded. Pilot families, names
assigned here, member modules from the pilot pool (D010-D015 from their verdict `members`):

- D001 config-edit (fixed): a/internal/adeflow, a/internal/apifiles, a/internal/connfiles, a/internal/repocfg, internal/agentcfg, internal/scripts
- D002 process-run (fixed): a/internal/gitclient, a/internal/githost/github, a/internal/gitprepare, internal/harness/claude, internal/harness/opencode, internal/scriptruns, internal/toolexec
- D003 tree-model (not-dup): a/frontend/src/ade/v2/files, a/frontend/src/studio/api, a/frontend/src/studio/project, a/frontend/src/studio/project/state, a/frontend/src/studio/views/documents, packages/docker-ui/src/components, packages/git-ui/src/components, packages/git-ui/src/lib
- D004 byte-lru (fixed): a/internal/cliprobe, a/internal/enginecache, a/internal/gitsession, a/internal/grpcclient
- D005 yaml-edit (fixed): a/internal/adeflow, a/internal/apifiles, internal/agentport, internal/configfs
- D006 markdown-render (not-dup): a/frontend/src/studio/proof, a/frontend/src/views/repo
- D007 sql-grouping-a (not-dup): a/internal/apifiles, a/internal/connfiles, a/internal/storage/repos, internal/appsettings, internal/appstorage, internal/configfs, internal/scriptruns, internal/scripts, internal/secrets
- D008 sql-grouping-b (not-dup): a/internal/apifiles, a/internal/dbmcp, a/internal/gitreview, a/internal/storage/repos, internal/scriptruns, internal/scripts, internal/sqlb
- D009 mcp-http (fixed): a/internal/ade, a/internal/connections, a/internal/dbmcp, a/internal/gitaskpass, a/internal/lannet, a/internal/mobileweb, a/internal/preconnect, internal/agentmcp, internal/agentsandbox, internal/appupdate, internal/docker, internal/localsock
- D010 studio-view-shell (not-dup): a/frontend/src/studio/views/browse, a/frontend/src/studio/views/console, a/frontend/src/studio/views/definition, a/frontend/src/studio/views/documents, a/frontend/src/studio/views/grid, a/frontend/src/studio/views/stream
- D011 config-validate-stem (not-dup): a/internal/configsync, a/internal/connfiles, a/internal/execrules, a/internal/repocfg, internal/agentcfg, internal/agentmcp, internal/scripts
- D012 file-to-db-projection (not-dup): a/internal/apifiles, a/internal/connfiles, a/internal/storage/repos, a/internal/taskfiles, internal/scripts
- D013 sandbox-denies (fixed): internal/agentsandbox, internal/harness/claude, internal/harness/opencode
- D014 delete-patch-record (not-dup): a/internal/ade, a/internal/bridge, a/internal/gitreview, a/internal/proof, a/internal/storage/repos, scripts/releaseretention
- D015 save-record (not-dup): a/internal/ade, a/internal/bridge, a/internal/gitreview, a/internal/gitsession, a/internal/storage/repos
- D016 monaco-edit-keys (fixed): a/frontend/src/ade/v2/context, a/frontend/src/ade/v2/files, a/frontend/src/ade/v2/notes, a/frontend/src/ade/v2/settings, a/frontend/src/ade/v2/workflows, a/frontend/src/studio/approvals, a/frontend/src/studio/editor, a/frontend/src/studio/views/documents, a/frontend/src/studio/views/shared/celleditor, a/frontend/src/views/repo, packages/workbench/src/editor, packages/workbench/src/llmPrompts

`a/` is `apps/kira-space/`. Fixed: D001 D002 D004 D005 D009 D013 D016. Judged `not-dup`: D003 D006 D007 D008
D010 D011 D012 D014 D015. A `not-dup` family returns only when a module outside its listed set joins it.

Function-level clusters fixed in P813/P814: `scripts/dedup/testdata/confirmed.json` in the throwaway, 68
clusters (origins p812 29, p807 21, both 18) over 166 distinct files; excluded by member span at ranking.
Their file list is `p825/confirmed-files.json` in the throwaway (rebuilt from `confirmed.json`).

## Deterministic signals (section 2.2)

`p825/arm.ts`: S1 raw 27, S2 raw 1373, candidates 56, guarded 6, consumers of one seam 23. Top 12 per lang
(`p825/arm.json`; `M-` ids from `finalize`; rank is capped lines times members times signal count):

Go:

- M-71444ccd rank 842238 signals 203: a/internal/adapters/clickhouse, a/internal/adapters/kafka, a/internal/adapters/mongo, a/internal/adapters/mysqlfamily, a/internal/adapters/postgres, a/internal/adapters/redis, a/internal/adapters/s3, a/internal/adapters/sqlite, a/internal/adapters/sqs
- M-b5795879 rank 705348 signals 8: a/internal/apifiles, a/internal/connfiles, a/internal/storage/repos, internal/appsettings, internal/appstorage, internal/configfs, internal/scriptruns, internal/scripts, internal/secrets
- M-353bd240 rank 678912 signals 12: a/internal/adapters/kafka, a/internal/adapters/mongo, a/internal/adapters/mysqlfamily, a/internal/adapters/postgres, a/internal/adapters/redis, a/internal/grpcclient, a/internal/httpclient, internal/docker
- M-31c2a731 rank 305892 signals 2: a/internal/ade, a/internal/adeflow, a/internal/apifiles, a/internal/configsync, a/internal/proof, a/internal/repocfg, a/internal/taskfiles, internal/agentport, internal/configfs
- M-ed947579 rank 213330 signals 5: a/internal/cliprobe, internal/docker, internal/harness, internal/harness/claude, internal/harness/claude/mcpinstall, internal/harness/opencode
- M-929ce436 rank 192000 signals 52: a/internal/adapters/clickhouse, a/internal/adapters/mysqlfamily, a/internal/adapters/redis, a/internal/adapters/sqlite
- M-a55d335f rank 192000 signals 11: a/internal/bridge, a/internal/connfiles, a/internal/storage/repos, internal/scripts
- M-c136e083 rank 192000 signals 248: a/internal/adapters/clickhouse, a/internal/adapters/mongo, a/internal/adapters/mysqlfamily, a/internal/adapters/postgres
- M-356137d9 rank 156264 signals 7: a/internal/bridge, a/internal/storage/repos, internal/scriptruns, internal/secrets
- M-2c3367d2 rank 149496 signals 6: a/internal/dbmcp, a/internal/mcpauth, a/internal/mobileweb, internal/agentmcp
- M-6826d264 rank 146592 signals 25: a/internal/adapters/mongo, a/internal/adapters/redis, a/internal/adapters/s3, a/internal/adapters/sqs
- M-66b625aa rank 138024 signals 18: a/internal/gitprepare, internal/harness/claude, internal/harness/opencode, internal/scriptruns

TS:

- M-b10706a1 rank 361476 signals 50: a/frontend/src/studio/views/browse, a/frontend/src/studio/views/console, a/frontend/src/studio/views/definition, a/frontend/src/studio/views/documents, a/frontend/src/studio/views/grid, a/frontend/src/studio/views/stream
- M-907644e4 rank 113694 signals 2: a/frontend/src/ade/v2/files, a/frontend/src/studio/editor, a/frontend/src/studio/views/httprequest, a/frontend/src/views/repo, packages/workbench/src/editor, packages/workbench/src/editor/monarch, packages/workbench/src/llmPrompts
- M-da555685 rank 108000 signals 7: a/frontend/src/studio/views/console, a/frontend/src/studio/views/grpcrequest, a/frontend/src/studio/views/httprequest
- M-c365c172 rank 96000 signals 3: a/frontend/src/studio/views/console, a/frontend/src/studio/views/grid, a/frontend/src/studio/views/grpcrequest, a/frontend/src/studio/views/stream
- M-1046b5b4 rank 76720 signals 1: a/frontend/src/studio/views/console, a/frontend/src/studio/views/grid, a/frontend/src/studio/views/grid/slick, a/frontend/src/studio/views/shared/slick, packages/git-ui/src/components, packages/git-ui/src/graph, packages/git-ui/src/lib
- M-e53f5788 rank 50172 signals 1: a/frontend/src/ade/v2/request, a/frontend/src/state, a/frontend/src/studio/approvals, a/frontend/src/views/repo, packages/shared, packages/shared/domain
- M-bd71396d rank 36000 signals 2: a/frontend/src/studio/views/console, a/frontend/src/studio/views/grid, packages/git-ui/src/components
- M-871ad763 rank 32454 signals 2: a/frontend/src/ade/v2/files, a/frontend/src/ade/v2/panel, a/frontend/src/ade/v2/review
- M-fb22fc0d rank 24052 signals 1: packages/git-ipc/src, packages/git-ipc/src/generated/gitwire, packages/shared/protocol, packages/shared/protocol/wire
- M-68707112 rank 17864 signals 1: packages/docker-ui/src/testing/ui, packages/workbench/src/testing/screenshots, packages/workbench/src/testing/ui, packages/workbench/src/testing/ui/scenarios
- M-0ed71314 rank 14250 signals 1: a/frontend/src/ade/v2/sessions, a/frontend/src/workbench, packages/workbench/src/automations/form
- M-ad7ecb7e rank 8391 signals 1: a/frontend/src/ade/v2/panel, a/frontend/src/ade/v2/run, a/frontend/src/ade/v2/services

S5 cross-package clones (`p825/clones.ts`, ratchet flags `--min-tokens 50 --min-lines 5`, `dupl -t 100`, prod scope
of `scopeFiles`): {"pairs": 192, "go": 44, "ts": 148, "crossModule": 81, "pairGroups": 37}. Pairs grouped by (module A, module B), ranked by union lines.
Only 3 go groups cross modules. Top per lang (`p825/clones.json`):

Go:

- 124 lines, 6 clones: a/internal/adapters/mysqlfamily <> a/internal/adapters/postgres
- 108 lines, 4 clones: internal/harness/claude <> internal/harness/opencode
- 30 lines, 2 clones: internal/agentcfg <> internal/agentctx

TS:

- 832 lines, 11 clones: packages/git-core/src/model <> packages/git-ipc/src
- 215 lines, 9 clones: a/frontend/src/studio/views/grpcrequest <> a/frontend/src/studio/views/httprequest
- 151 lines, 2 clones: packages/git-core/src/preflight <> packages/git-ipc/src
- 138 lines, 6 clones: a/frontend/src/studio/views/console <> a/frontend/src/studio/views/grid
- 66 lines, 2 clones: a/frontend/src/studio/views/console <> a/frontend/src/studio/views/shared
- 62 lines, 2 clones: a/frontend/src/ade/v2/context <> a/frontend/src/ade/v2/settings
- 60 lines, 3 clones: a/frontend/src/studio/views/documents <> a/frontend/src/studio/views/grid
- 58 lines, 3 clones: packages/git-ui/src/lib <> packages/git-ui/src/state
- 56 lines, 3 clones: a/frontend/src/studio/api <> a/frontend/src/studio/project
- 46 lines, 1 clones: packages/git-core/src/store <> packages/git-ipc/src
- 45 lines, 2 clones: a/frontend/src/studio/workbench/exec <> packages/git-ui/src/components/dialogs
- 40 lines, 2 clones: packages/workbench/src/automations/run <> packages/workbench/src/automations/schedule

## Card slices (section 2.3)

`p825/slices/I<n>.md` from `p825/cards.md` via `p825/slice.ts`. No slice exceeds 70 KB, no split. 397 of
399 cards sliced; `scripts/releaseindex` and `scripts/releaseretention` are out of scope (`scripts/`).
`apps/kira-space` root, `cmd/g1measure` and `tools` go to I1 (the plan leaves them unassigned).

| Unit | Cards | Bytes |
|---|---|---|
| I1 | 61 | 20,093 |
| I2 | 51 | 21,734 |
| I3 | 67 | 23,598 |
| I4 | 14 | 5,800 |
| I5 | 40 | 21,103 |
| I6 | 55 | 25,162 |
| I7 | 109 | 40,103 |

Total 397 cards: go 193 (I1-I4), ts 204 (I5-I7).

## Deviations

- `GO_SKIP` regex still drops `testdata|vendor|flowharness|...|tests` and `test/` dirs; reference count uses the same.
- Prompt `inventory.md` carries two extra placeholders, `{{vocabPath}}` and `{{skipPath}}`, beside the
  survey ones. `p825/skip.txt` holds the exclusion list (names and member modules only).
- Map arm `finalize` ids are `M-` hashes, not `F` ids; `F001`... are assigned in step 4.

## Throwaway files (rebuild source)

Patches against `d8628d451^`:

````diff

diff --git a/scripts/dedup/featscan.ts b/scripts/dedup/featscan.ts
index 541caf4ab..b1ac8af9f 100644
--- a/scripts/dedup/featscan.ts
+++ b/scripts/dedup/featscan.ts
@@ -67,7 +67,7 @@ export interface Scan {
 
 const GO_MOD = 'github.com/kirathecat/kira-studio';
 const GO_SKIP =
-  /(^|\/)(testdata|vendor|node_modules|flowharness|flowtest|testsupport|ipcfixture|layeringtest|testx|tests|adapters)(\/|$)|test\/|[a-z]test$/;
+  /(^|\/)(testdata|vendor|node_modules|flowharness|flowtest|testsupport|ipcfixture|layeringtest|testx|tests)(\/|$)|test\/|[a-z]test$/;
 const TS_ROOT = /^(?:apps\/[^/]+\/frontend\/(?:src|mobile)|packages\/(?:[^/]+\/src|shared))\//;
 const TS_SKIP = /\.(?:spec|test)\.|\.d\.ts$|(^|\/)(?:__tests__|tests|testdata|fixtures|stories)\//;
 /** Standard-library packages that name a capability; every third-party import counts as one too. */
diff --git a/scripts/dedup/features.ts b/scripts/dedup/features.ts
index 355bfd992..b716baf5e 100644
--- a/scripts/dedup/features.ts
+++ b/scripts/dedup/features.ts
@@ -126,8 +126,9 @@ interface Head {
 }
 
 function head(): Head {
-  const scan = scanSource(treeSource(ROOT));
-  return { scan, calls: loadCalls(scan, ROOT) };
+  const tree = process.env.P825_TREE ?? ROOT;
+  const scan = scanSource(treeSource(tree));
+  return { scan, calls: loadCalls(scan, tree) };
 }
 
 // Map arm.
@@ -472,9 +473,10 @@ function dossierCommand(id: string): number {
 // Cards.
 
 function cardsCommand(o: { rev?: string; tree?: string; lang?: string; out?: string }): number {
-  const src = o.rev ? revSource(o.rev) : treeSource(resolve(o.tree ?? ROOT));
+  const p825 = process.env.P825_TREE;
+  const src = o.rev ? revSource(o.rev) : treeSource(resolve(o.tree ?? p825 ?? ROOT));
   const scan = scanSource(src);
-  const h = !o.rev && !o.tree ? loadCalls(scan, ROOT) : null;
+  const h = !o.rev && (p825 || !o.tree) ? loadCalls(scan, p825 ?? ROOT) : null;
   const langs = o.lang ? [o.lang as 'go' | 'ts'] : (['go', 'ts'] as const);
   const text = langs
     .map(
diff --git a/scripts/dedup/prompts/feature-judge.md b/scripts/dedup/prompts/feature-judge.md
index 5863407af..32fd6700f 100644
--- a/scripts/dedup/prompts/feature-judge.md
+++ b/scripts/dedup/prompts/feature-judge.md
@@ -7,11 +7,11 @@ one shared module would remove. Model: opus. Read-only on source.
 
 - Never edit source, never push, never commit. Write only `{{outPath}}`.
 - Source lives in `{{projectPath}}`. Standards: `{{projectPath}}/CLAUDE.md` and
-  `{{projectPath}}/docs/ARCHITECTURE.md`; read both before judging.
+  `{{projectPath}}/docs/ARCHITECTURE.md` (index) and the `docs/architecture/` files it names; read both before judging. Also read `{{projectPath}}/docs/architecture/primitives.md` (required).
 - The dossier `{{cardsPath}}` holds the members: per module its doc, exports, capability imports,
   calls, the modules that call it, which guarded seams it calls, and the key units with
   `file:start-end` and sizes. The dossier is a lead, not proof: the family may be a false grouping.
-- Do not read `plans/`, `scripts/dedup/testdata/`, other units' run directories or any earlier
+- Do not read `plans/`, `docs/v0.3.30/`, `/tmp/kira-p825-map/scripts/dedup/testdata/`, `scripts/dedup/testdata/`, other units' run directories or any earlier
   duplication verdict. Judge from the code.
 - Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with `projectPath:
   {{projectPath}}` before any Read or Grep for a symbol, caller or call-graph question. Call it at
diff --git a/scripts/dedup/prompts/survey.md b/scripts/dedup/prompts/survey.md
index 547a436c5..333d8a79b 100644
--- a/scripts/dedup/prompts/survey.md
+++ b/scripts/dedup/prompts/survey.md
@@ -6,13 +6,13 @@ Find features that several modules implement separately. Model: opus. Read-only
 
 - Never edit source, never push, never commit. Write only `{{outPath}}`.
 - Source lives in `{{projectPath}}`. Standards: `{{projectPath}}/CLAUDE.md` and
-  `{{projectPath}}/docs/ARCHITECTURE.md`; read both first.
+  `{{projectPath}}/docs/ARCHITECTURE.md` (index) and the `docs/architecture/` files it names; read both first. Also read `{{projectPath}}/docs/architecture/primitives.md` (required).
 - {{treeNote}}
 - Module cards in `{{cardsPath}}`: one `## <dir> <lang> <lines>L` block per Go package or frontend
   module with `doc`, `exports`, `caps` (capability and third-party imports), `calls` (modules it
   calls, with edge counts) and `guard` (`seam <id>`: the module is the sanctioned owner of family
   `<id>`; `uses <id>`: it adopts that seam; `U<n>`: it holds a UI-rule owner file).
-- Do not read `plans/`, `scripts/dedup/testdata/`, other units' run directories or any earlier
+- Do not read `plans/`, `docs/v0.3.30/`, `/tmp/kira-p825-map/scripts/dedup/testdata/`, `scripts/dedup/testdata/`, other units' run directories or any earlier
   duplication verdict: the survey is blind on purpose.
 - Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with `projectPath:
   {{projectPath}}` before any Read or Grep for a symbol, caller or call-graph question. Call it at
````

`p825/arm.ts`:

````ts
// P825 map arm S1+S2 on the chapter tree. Run: bun p825/arm.ts
import { writeFileSync } from 'node:fs';
import { finalize, s1, s2 } from '../scripts/dedup/featarm';
import { loadCalls, scanSource, treeSource } from '../scripts/dedup/featscan';

const W = process.env.P825_TREE ?? '/home/user/kira-space/.claude/worktrees/v0330';
const scan = scanSource(treeSource(W));
const calls = loadCalls(scan, W);
const one = s1(scan);
const two = s2(scan, calls);
const pool = finalize(scan, [...one.raws, ...two], calls);
const out: Record<string, unknown> = {
  counts: { s1: one.raws.length, s2: two.length, candidates: pool.candidates.length, guarded: pool.guarded.length, consumers: pool.consumers.length },
};
for (const lang of ['go', 'ts'] as const)
  out[lang] = pool.candidates
    .filter((c) => c.lang === lang)
    .slice(0, 12)
    .map((c) => ({ id: c.id, rank: c.rank, lines: c.lines, packages: c.packages, signals: c.signals.slice(0, 3), nSignals: c.signals.length }));
writeFileSync(new URL('arm.json', import.meta.url), `${JSON.stringify(out, null, 1)}\n`);
console.log(JSON.stringify(out.counts));
````

`p825/clones.ts`:

````ts
// P825 S5: cross-package clone pairs over the prod scope (jscpd + dupl, ratchet flags). Run: bun p825/clones.ts
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';

const W = process.env.P825_TREE ?? '/home/user/kira-space/.claude/worktrees/v0330';
const D = `${W}/scripts/dedup`;
const { JSCPD_MIN_TOKENS, JSCPD_MIN_LINES, DUPL_THRESHOLD, git, readJson } = await import(`${D}/config.ts`);
const { pathExemptions } = await import(`${D}/exempt.ts`);
const { classify } = await import(`${D}/files.ts`);
const { scanSource, treeSource } = await import('../scripts/dedup/featscan');

const skip = pathExemptions().flatMap((e: { res: RegExp[] }) => e.res);
const prod: string[] = [];
for (const path of git(['ls-files', '-z'], W).split('\0').filter(Boolean)) {
  if (!existsSync(join(W, path)) || skip.some((re: RegExp) => re.test(path))) continue;
  const head = /\.(?:go|ts|mts|mjs|js|vue)$/.test(path) ? readFileSync(join(W, path), 'utf8').split('\n', 5) : null;
  if (classify(path, head, new Set()).class === 'prod') prod.push(path);
}
const scan = scanSource(treeSource(W));
interface Pair { a: string; as: number; ae: number; b: string; bs: number; be: number }
const pairs: { lang: 'go' | 'ts'; p: Pair }[] = [];

const jsFiles = prod.filter((f) => /\.(?:ts|mts|mjs|js|vue)$/.test(f));
const dir = mkdtempSync(join(tmpdir(), 'jscpd-'));
writeFileSync(join(dir, 'config.json'), '{}');
spawnSync(join(W, 'node_modules/.bin/jscpd'), ['-c', join(dir, 'config.json'), '--format', 'typescript,javascript,vue', '--min-tokens', String(JSCPD_MIN_TOKENS), '--min-lines', String(JSCPD_MIN_LINES), '--reporters', 'json', '--output', dir, '--absolute', '--silent', ...jsFiles], { cwd: W, maxBuffer: 1 << 28 });
const rep = readJson(join(dir, 'jscpd-report.json')) as { duplicates: { firstFile: { name: string; start: number; end: number }; secondFile: { name: string; start: number; end: number } }[] };
for (const d of rep.duplicates)
  pairs.push({ lang: 'ts', p: { a: relative(W, d.firstFile.name), as: d.firstFile.start, ae: d.firstFile.end, b: relative(W, d.secondFile.name), bs: d.secondFile.start, be: d.secondFile.end } });
rmSync(dir, { recursive: true, force: true });

const goFiles = prod.filter((f) => f.endsWith('.go'));
const r = spawnSync('go', ['tool', 'dupl', '-files', '-plumbing', '-t', String(DUPL_THRESHOLD)], { cwd: W, input: goFiles.join('\n'), encoding: 'utf8', maxBuffer: 1 << 28 });
for (const line of r.stdout.split('\n')) {
  const m = /^(.+?):(\d+)-(\d+): duplicate of (.+?):(\d+)-(\d+)$/.exec(line);
  if (m) pairs.push({ lang: 'go', p: { a: m[1], as: +m[2], ae: +m[3], b: m[4], bs: +m[5], be: +m[6] } });
}

const union = (rs: [string, number, number][]): number => {
  const by = new Map<string, [number, number][]>();
  for (const [f, s, e] of rs) by.set(f, [...(by.get(f) ?? []), [Math.min(s, e), Math.max(s, e)]]);
  let t = 0;
  for (const v of by.values()) {
    v.sort((x, y) => x[0] - y[0]);
    let [cs, ce] = v[0];
    for (const [s, e] of v.slice(1)) {
      if (s > ce) { t += ce - cs + 1; [cs, ce] = [s, e]; } else if (e > ce) ce = e;
    }
    t += ce - cs + 1;
  }
  return t;
};
const groups = new Map<string, { lang: string; A: string; B: string; spans: [string, number, number][] }>();
let cross = 0;
for (const { lang, p } of pairs) {
  const A = scan.fileModule.get(p.a), B = scan.fileModule.get(p.b);
  if (!A || !B || A === B) continue;
  cross++;
  const [x, y] = A < B ? [A, B] : [B, A];
  const k = `${lang}\0${x}\0${y}`;
  const g = groups.get(k) ?? { lang, A: x, B: y, spans: [] };
  g.spans.push([p.a, p.as, p.ae], [p.b, p.bs, p.be]);
  groups.set(k, g);
}
const rows = [...groups.values()].map((g) => ({ lang: g.lang, a: g.A, b: g.B, unionLines: union(g.spans), clones: g.spans.length / 2, files: [...new Set(g.spans.map((s) => s[0]))].sort().slice(0, 6) }));
const out: Record<string, unknown> = { counts: { pairs: pairs.length, go: pairs.filter((x) => x.lang === 'go').length, ts: pairs.filter((x) => x.lang === 'ts').length, crossModule: cross, pairGroups: rows.length } };
for (const lang of ['go', 'ts']) out[lang] = rows.filter((r) => r.lang === lang).sort((x, y) => y.unionLines - x.unionLines).slice(0, 12);
writeFileSync(new URL('clones.json', import.meta.url), `${JSON.stringify(out, null, 1)}\n`);
console.log(JSON.stringify(out.counts));
````

`p825/slice.ts`:

````ts
// P825 card slices I1..I7 (section 2.3). Run: bun p825/slice.ts
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
const text = readFileSync(new URL('cards.md', import.meta.url), 'utf8');
const blocks = text.split(/\n(?=## )/).filter((b) => b.startsWith('## ')).map((b) => b.replace(/\n+# Frontend modules\s*$/, '').trimEnd());
const slice = (dir: string, lang: string): string | null => {
  if (dir.startsWith('scripts/')) return null; // out of scope
  if (lang === 'go') {
    if (dir.startsWith('apps/kira-space/internal/adapters/') || dir === 'apps/kira-space/internal/adapters') return 'I4';
    if (dir.startsWith('apps/kira-space/internal/')) return /^[a-f]/.test(dir.slice('apps/kira-space/internal/'.length)) ? 'I1' : 'I2';
    if (dir.startsWith('apps/kira-space')) return 'I1'; // root, cmd, tools
    if (dir.startsWith('internal/')) return 'I3';
    return null;
  }
  if (dir.startsWith('packages/')) return 'I7';
  if (dir.startsWith('apps/kira-space/frontend/src/studio/') || dir === 'apps/kira-space/frontend/src/studio') return 'I5';
  return 'I6';
};
const by = new Map<string, string[]>();
const dropped: string[] = [];
for (const b of blocks) {
  const [, dir, lang] = /^## (\S+) (go|ts) /.exec(b)!;
  const s = slice(dir, lang);
  if (!s) { dropped.push(dir); continue; }
  by.set(s, [...(by.get(s) ?? []), b]);
}
mkdirSync(new URL('slices/', import.meta.url), { recursive: true });
for (const [s, bs] of [...by].sort()) {
  const t = `${bs.join('\n')}\n`;
  writeFileSync(new URL(`slices/${s}.md`, import.meta.url), t);
  console.log(s, bs.length, 'cards', Buffer.byteLength(t), 'bytes');
}
console.log('dropped', dropped.join(' '));
````

`p825/group.ts`:

````ts
// P825 cross-compare step 1 (section 2.4): group inventory units by exact phrase. Run: bun p825/group.ts
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
const dir = new URL('units/', import.meta.url);
interface Mod { module: string; features: { phrase: string; role: 'owns' | 'calls' }[]; evidence?: Record<string, string> }
const mods: Mod[] = [];
for (const f of readdirSync(dir).filter((n) => /^I\d+[a-z]?\.jsonl$/.test(n)))
  for (const l of readFileSync(new URL(f, dir), 'utf8').split('\n').filter(Boolean)) {
    const m = JSON.parse(l) as Mod;
    if (m.module) mods.push(m);
  }
const langOf = (m: string) => (/^(apps\/kira-space\/frontend|packages)\//.test(m) ? 'ts' : 'go');
const by = new Map<string, { module: string; role: string; evidence?: string }[]>();
for (const m of mods)
  for (const ft of m.features) {
    const k = `${langOf(m.module)}\0${ft.phrase}`;
    by.set(k, [...(by.get(k) ?? []), { module: m.module, role: ft.role, evidence: m.evidence?.[ft.phrase] }]);
  }
const groups = [...by]
  .map(([k, members]) => ({ lang: k.split('\0')[0], phrase: k.split('\0')[1], members }))
  .filter((g) => g.members.filter((x) => x.role === 'owns').length >= 2)
  .sort((a, b) => b.members.filter((x) => x.role === 'owns').length - a.members.filter((x) => x.role === 'owns').length || (a.phrase < b.phrase ? -1 : 1));
writeFileSync(new URL('groups.json', import.meta.url), `${JSON.stringify(groups, null, 1)}\n`);
console.log(`modules ${mods.length}, groups ${groups.length}`);
````

`p825/prompts/inventory.md`:

````md
# Inventory modules {{unit}}

List the features each module in one card slice implements. Model: opus. Read-only on source. This is
step 1 of a feature survey only: no comparison, no families.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`, plus appends to
  `{{vocabPath}}` (one new phrase per line, nothing else).
- Source lives in `{{projectPath}}`. Standards: `{{projectPath}}/CLAUDE.md`,
  `{{projectPath}}/docs/ARCHITECTURE.md` (index) and the `docs/architecture/` files it names; read
  them first. Also read `{{projectPath}}/docs/architecture/primitives.md` (required).
- {{treeNote}}
- Module cards in `{{cardsPath}}`: one `## <dir> <lang> <lines>L` block per Go package or frontend
  module with `doc`, `exports`, `caps` (capability and third-party imports), `calls` (modules it
  calls, with edge counts) and `guard` (`seam <id>`: sanctioned owner of family `<id>`; `uses <id>`:
  adopts that seam; `U<n>`: holds a UI-rule owner file).
- Do not read `plans/`, `docs/v0.3.30/`, `/tmp/kira-p825-map/scripts/dedup/testdata/`, other units'
  output files or any earlier duplication verdict: the inventory is blind on purpose.
- Skip list `{{skipPath}}`: families already fixed or judged not duplicates, with member modules. Do
  not spend codegraph calls re-checking them; still list every module's features normally.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with `projectPath:
  {{projectPath}}` before any Read or Grep for a symbol, caller or call-graph question. Call it at
  least once per 10 modules. The orchestrator checks your log for these calls.

## Task

For every module in the slice, name 1 to 4 features it implements, each with a role and evidence.

- Feature: a capability a maintainer would give its own module. A flow (load, validate, save with
  conflict, notify), a lifecycle, a store, a protocol client, an editor pane. Never a helper
  function or a type.
- Role `owns`: the module holds the logic (lifecycle, state handling, algorithm). Give one `file:line`
  of the main entry. Role `calls`: the module uses another module's implementation of the feature.
- Phrase vocabulary `{{vocabPath}}`: one phrase per line. Reuse an existing phrase verbatim when the
  feature matches; append a new phrase only when none fits. The same words for the same feature is
  what makes the later comparison by string work. Read the file before you start and again before
  you finish; units before you may have appended.
- Adapters (unit I4): one implementation per DB kind behind one interface is parallel by design. Report
  only helper features each adapter rebuilds: TLS or SSH setup, DSN build, type mapping, paging,
  identifier quoting, error mapping, connection pooling. Use `calls` for the interface.
- A module that only declares types, constants, wire structs or generated code gets features `[]`.

## Output

`{{outPath}}`: one JSON object per line, no other lines, one `module` line per card in card order,
every card of the slice exactly once, no family lines:

```json
{ "module": "<dir exactly as in the card heading>", "features": [{"phrase": "vocabulary phrase", "role": "owns|calls"}], "evidence": {"vocabulary phrase": "file:line"} }
```

- `evidence` holds one entry per `owns` phrase and none for `calls`.

Report in one line: modules written, new vocabulary phrases appended.
````

`p825/vocab.txt`:

````text
agent sandbox tool denials
byte-budget lru cache
clipboard copy and read
coalesce in-flight calls
config file edit (read-modify-save with conflict retry)
config folder store (list read save hash watch)
debounce and throttle
dialog and modal surface
dom event listener
error to ipc code mapping
in-process event bus
file watching
git diff and patch
id generation
in-memory ts cache
list virtualization
local storage sync
loopback mcp http server
monaco edit keys and undoable replace
number date size formatting
path match and glob
polling timer
go string quote and escape
retry with backoff
run git command
spawn a process
studio view runtime (connection gate, runtime and page stores)
supervised process run (own session, timeout, graceful cancel)
yaml edit keeping comments
tree model
markdown render
sql query build
studio view shell
config validation
file to db projection
delete or patch record
save record
````

`p825/skip.txt`:

````text
D001 config-edit (fixed): apps/kira-space/internal/adeflow, apps/kira-space/internal/apifiles, apps/kira-space/internal/connfiles, apps/kira-space/internal/repocfg, internal/agentcfg, internal/scripts
D002 process-run (fixed): apps/kira-space/internal/gitclient, apps/kira-space/internal/githost/github, apps/kira-space/internal/gitprepare, internal/harness/claude, internal/harness/opencode, internal/scriptruns, internal/toolexec
D003 tree-model (not-dup): apps/kira-space/frontend/src/ade/v2/files, apps/kira-space/frontend/src/studio/api, apps/kira-space/frontend/src/studio/project, apps/kira-space/frontend/src/studio/project/state, apps/kira-space/frontend/src/studio/views/documents, packages/docker-ui/src/components, packages/git-ui/src/components, packages/git-ui/src/lib
D004 byte-lru (fixed): apps/kira-space/internal/cliprobe, apps/kira-space/internal/enginecache, apps/kira-space/internal/gitsession, apps/kira-space/internal/grpcclient
D005 yaml-edit (fixed): apps/kira-space/internal/adeflow, apps/kira-space/internal/apifiles, internal/agentport, internal/configfs
D006 markdown-render (not-dup): apps/kira-space/frontend/src/studio/proof, apps/kira-space/frontend/src/views/repo
D007 sql-grouping-a (not-dup): apps/kira-space/internal/apifiles, apps/kira-space/internal/connfiles, apps/kira-space/internal/storage/repos, internal/appsettings, internal/appstorage, internal/configfs, internal/scriptruns, internal/scripts, internal/secrets
D008 sql-grouping-b (not-dup): apps/kira-space/internal/apifiles, apps/kira-space/internal/dbmcp, apps/kira-space/internal/gitreview, apps/kira-space/internal/storage/repos, internal/scriptruns, internal/scripts, internal/sqlb
D009 mcp-http (fixed): apps/kira-space/internal/ade, apps/kira-space/internal/connections, apps/kira-space/internal/dbmcp, apps/kira-space/internal/gitaskpass, apps/kira-space/internal/lannet, apps/kira-space/internal/mobileweb, apps/kira-space/internal/preconnect, internal/agentmcp, internal/agentsandbox, internal/appupdate, internal/docker, internal/localsock
D010 studio-view-shell (not-dup): apps/kira-space/frontend/src/studio/views/browse, apps/kira-space/frontend/src/studio/views/console, apps/kira-space/frontend/src/studio/views/definition, apps/kira-space/frontend/src/studio/views/documents, apps/kira-space/frontend/src/studio/views/grid, apps/kira-space/frontend/src/studio/views/stream
D011 config-validate-stem (not-dup): apps/kira-space/internal/configsync, apps/kira-space/internal/connfiles, apps/kira-space/internal/execrules, apps/kira-space/internal/repocfg, internal/agentcfg, internal/agentmcp, internal/scripts
D012 file-to-db-projection (not-dup): apps/kira-space/internal/apifiles, apps/kira-space/internal/connfiles, apps/kira-space/internal/storage/repos, apps/kira-space/internal/taskfiles, internal/scripts
D013 sandbox-denies (fixed): internal/agentsandbox, internal/harness/claude, internal/harness/opencode
D014 delete-patch-record (not-dup): apps/kira-space/internal/ade, apps/kira-space/internal/bridge, apps/kira-space/internal/gitreview, apps/kira-space/internal/proof, apps/kira-space/internal/storage/repos, scripts/releaseretention
D015 save-record (not-dup): apps/kira-space/internal/ade, apps/kira-space/internal/bridge, apps/kira-space/internal/gitreview, apps/kira-space/internal/gitsession, apps/kira-space/internal/storage/repos
D016 monaco-edit-keys (fixed): apps/kira-space/frontend/src/ade/v2/context, apps/kira-space/frontend/src/ade/v2/files, apps/kira-space/frontend/src/ade/v2/notes, apps/kira-space/frontend/src/ade/v2/settings, apps/kira-space/frontend/src/ade/v2/workflows, apps/kira-space/frontend/src/studio/approvals, apps/kira-space/frontend/src/studio/editor, apps/kira-space/frontend/src/studio/views/documents, apps/kira-space/frontend/src/studio/views/shared/celleditor, apps/kira-space/frontend/src/views/repo, packages/workbench/src/editor, packages/workbench/src/llmPrompts
````

## Unit I1

Audit: `{"unit":"I1","agent":"a8f3cfb45d4aa026b","fresh":208437,"total":4293591,"steps":33,"model":"claude-opus-5-5","seconds":161,"codegraph":8,"forbidden":[],"cards":61,"lines":61,"missing":[],"extra":[],"dup":[],"families":0}`

Output (`p825/units/I1.jsonl`):

```jsonl
{"module": "apps/kira-space", "features": [{"phrase": "desktop app startup", "role": "owns"}, {"phrase": "single-instance lock", "role": "calls"}, {"phrase": "id generation", "role": "calls"}, {"phrase": "composition root wiring", "role": "calls"}], "evidence": {"desktop app startup": "apps/kira-space/main.go:72"}}
{"module": "apps/kira-space/cmd/g1measure", "features": [{"phrase": "process tree memory measure", "role": "owns"}], "evidence": {"process tree memory measure": "apps/kira-space/cmd/g1measure/main.go:15"}}
{"module": "apps/kira-space/internal/adapterhost", "features": [{"phrase": "db op scheduler (run, cancel, list running ops)", "role": "owns"}, {"phrase": "per-connection rate throttle", "role": "owns"}, {"phrase": "live adapter connect and teardown", "role": "owns"}, {"phrase": "cached db page read", "role": "owns"}], "evidence": {"db op scheduler (run, cancel, list running ops)": "apps/kira-space/internal/adapterhost/host.go:200", "per-connection rate throttle": "apps/kira-space/internal/adapterhost/throttle.go:80", "live adapter connect and teardown": "apps/kira-space/internal/adapterhost/router.go:158", "cached db page read": "apps/kira-space/internal/adapterhost/data.go:44"}}
{"module": "apps/kira-space/internal/ade", "features": [{"phrase": "agent task board", "role": "owns"}, {"phrase": "workflow run engine", "role": "owns"}, {"phrase": "agent session tracker", "role": "owns"}, {"phrase": "task branch rebase run", "role": "owns"}], "evidence": {"agent task board": "apps/kira-space/internal/ade/board.go:247", "workflow run engine": "apps/kira-space/internal/ade/runs.go:668", "agent session tracker": "apps/kira-space/internal/ade/tracker.go:145", "task branch rebase run": "apps/kira-space/internal/ade/rebase.go:422"}}
{"module": "apps/kira-space/internal/adeflow", "features": [{"phrase": "workflow step library", "role": "owns"}, {"phrase": "config validation", "role": "owns"}, {"phrase": "journaled multi-file write with rollback", "role": "owns"}, {"phrase": "config folder store (list read save hash watch)", "role": "calls"}], "evidence": {"workflow step library": "apps/kira-space/internal/adeflow/steps.go:198", "config validation": "apps/kira-space/internal/adeflow/reader.go:177", "journaled multi-file write with rollback": "apps/kira-space/internal/adeflow/rename.go:420"}}
{"module": "apps/kira-space/internal/agentapi", "features": [{"phrase": "agent api request send under policy", "role": "owns"}, {"phrase": "api variable substitution", "role": "calls"}, {"phrase": "http host allow rule", "role": "calls"}], "evidence": {"agent api request send under policy": "apps/kira-space/internal/agentapi/send.go:32"}}
{"module": "apps/kira-space/internal/agentnotify", "features": [{"phrase": "desktop notification routing", "role": "owns"}], "evidence": {"desktop notification routing": "apps/kira-space/internal/agentnotify/agentnotify.go:136"}}
{"module": "apps/kira-space/internal/agentusage", "features": [{"phrase": "agent usage limit tracking", "role": "owns"}], "evidence": {"agent usage limit tracking": "apps/kira-space/internal/agentusage/agentusage.go:85"}}
{"module": "apps/kira-space/internal/apiaccess", "features": [{"phrase": "http host allow rule", "role": "owns"}], "evidence": {"http host allow rule": "apps/kira-space/internal/apiaccess/hostrule.go:27"}}
{"module": "apps/kira-space/internal/apifiles", "features": [{"phrase": "file to db projection", "role": "owns"}, {"phrase": "postman import", "role": "owns"}, {"phrase": "config folder store (list read save hash watch)", "role": "calls"}, {"phrase": "yaml edit keeping comments", "role": "calls"}], "evidence": {"file to db projection": "apps/kira-space/internal/apifiles/store.go:103", "postman import": "apps/kira-space/internal/apifiles/import.go:103"}}
{"module": "apps/kira-space/internal/apivars", "features": [{"phrase": "api variable substitution", "role": "owns"}, {"phrase": "gated secret reveal", "role": "owns"}, {"phrase": "secret value masking in output", "role": "owns"}], "evidence": {"api variable substitution": "apps/kira-space/internal/apivars/resolve.go:87", "gated secret reveal": "apps/kira-space/internal/apivars/reveal.go:31", "secret value masking in output": "apps/kira-space/internal/apivars/mask.go:12"}}
{"module": "apps/kira-space/internal/appcore", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/appshell", "features": [{"phrase": "app menu template", "role": "owns"}, {"phrase": "native file dialog", "role": "calls"}], "evidence": {"app menu template": "apps/kira-space/internal/appshell/menu.go:14"}}
{"module": "apps/kira-space/internal/appwire", "features": [{"phrase": "composition root wiring", "role": "owns"}], "evidence": {"composition root wiring": "apps/kira-space/internal/appwire/appwire.go:328"}}
{"module": "apps/kira-space/internal/bridge", "features": [{"phrase": "window tab persistence and move", "role": "owns"}, {"phrase": "git window connection registry", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "calls"}, {"phrase": "agent task board", "role": "calls"}], "evidence": {"window tab persistence and move": "apps/kira-space/internal/bridge/tabs.go:77", "git window connection registry": "apps/kira-space/internal/bridge/gitwindows.go:63"}}
{"module": "apps/kira-space/internal/bridge/adewire", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/buildinfo", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/cliprobe", "features": [{"phrase": "cli locate and version probe", "role": "owns"}, {"phrase": "ttl result cache", "role": "owns"}], "evidence": {"cli locate and version probe": "apps/kira-space/internal/cliprobe/locate.go:37", "ttl result cache": "apps/kira-space/internal/cliprobe/cache.go:42"}}
{"module": "apps/kira-space/internal/clisetup", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/codeworkspace", "features": [{"phrase": "code search over repo files", "role": "owns"}, {"phrase": "file write with base-hash conflict", "role": "owns"}, {"phrase": "repo import", "role": "owns"}, {"phrase": "git diff and patch", "role": "calls"}], "evidence": {"code search over repo files": "apps/kira-space/internal/codeworkspace/search.go:170", "file write with base-hash conflict": "apps/kira-space/internal/codeworkspace/edit.go:75", "repo import": "apps/kira-space/internal/codeworkspace/import.go:56"}}
{"module": "apps/kira-space/internal/config", "features": [{"phrase": "app home paths and layout", "role": "owns"}, {"phrase": "single-instance lock", "role": "calls"}], "evidence": {"app home paths and layout": "apps/kira-space/internal/config/paths.go:43"}}
{"module": "apps/kira-space/internal/configsync", "features": [{"phrase": "shared config pull from git", "role": "owns"}, {"phrase": "three-way config merge", "role": "owns"}, {"phrase": "journaled multi-file write with rollback", "role": "owns"}, {"phrase": "retry with backoff", "role": "calls"}], "evidence": {"shared config pull from git": "apps/kira-space/internal/configsync/service.go:299", "three-way config merge": "apps/kira-space/internal/configsync/merge.go:25", "journaled multi-file write with rollback": "apps/kira-space/internal/configsync/apply.go:236"}}
{"module": "apps/kira-space/internal/connections", "features": [{"phrase": "db connection lifecycle (connect, disconnect, test)", "role": "owns"}, {"phrase": "coalesce in-flight calls", "role": "owns"}, {"phrase": "gated secret reveal", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "calls"}], "evidence": {"db connection lifecycle (connect, disconnect, test)": "apps/kira-space/internal/connections/service.go:577", "coalesce in-flight calls": "apps/kira-space/internal/connections/service.go:583", "gated secret reveal": "apps/kira-space/internal/connections/service.go:453"}}
{"module": "apps/kira-space/internal/connfiles", "features": [{"phrase": "file to db projection", "role": "owns"}, {"phrase": "config validation", "role": "owns"}, {"phrase": "config folder store (list read save hash watch)", "role": "calls"}, {"phrase": "config file edit (read-modify-save with conflict retry)", "role": "calls"}], "evidence": {"file to db projection": "apps/kira-space/internal/connfiles/projection.go:67", "config validation": "apps/kira-space/internal/connfiles/validate.go:68"}}
{"module": "apps/kira-space/internal/datagrip", "features": [{"phrase": "datagrip connection import", "role": "owns"}, {"phrase": "macos keychain password read", "role": "owns"}], "evidence": {"datagrip connection import": "apps/kira-space/internal/datagrip/scan.go:47", "macos keychain password read": "apps/kira-space/internal/datagrip/keychain_darwin.go:24"}}
{"module": "apps/kira-space/internal/dbaudit", "features": [{"phrase": "mcp tool call audit log", "role": "owns"}], "evidence": {"mcp tool call audit log": "apps/kira-space/internal/dbaudit/recorder.go:108"}}
{"module": "apps/kira-space/internal/dbmcp", "features": [{"phrase": "db mcp tool server", "role": "owns"}, {"phrase": "agent approval broker", "role": "owns"}, {"phrase": "statement permission gate", "role": "owns"}, {"phrase": "loopback mcp http server", "role": "calls"}], "evidence": {"db mcp tool server": "apps/kira-space/internal/dbmcp/server.go:361", "agent approval broker": "apps/kira-space/internal/dbmcp/approval.go:504", "statement permission gate": "apps/kira-space/internal/dbmcp/permissions.go:99"}}
{"module": "apps/kira-space/internal/editorlaunch", "features": [{"phrase": "external editor launch", "role": "owns"}, {"phrase": "spawn a process", "role": "owns"}], "evidence": {"external editor launch": "apps/kira-space/internal/editorlaunch/launch.go:14", "spawn a process": "apps/kira-space/internal/editorlaunch/launch.go:20"}}
{"module": "apps/kira-space/internal/enginecache", "features": [{"phrase": "db page and count cache with generations", "role": "owns"}, {"phrase": "byte-budget lru cache", "role": "calls"}], "evidence": {"db page and count cache with generations": "apps/kira-space/internal/enginecache/cache.go:133"}}
{"module": "apps/kira-space/internal/execcmd", "features": [{"phrase": "agent shell command parse (no eval)", "role": "owns"}, {"phrase": "command effect classification", "role": "owns"}, {"phrase": "spawn a process", "role": "owns"}], "evidence": {"agent shell command parse (no eval)": "apps/kira-space/internal/execcmd/parse.go:55", "command effect classification": "apps/kira-space/internal/execcmd/classify.go:37", "spawn a process": "apps/kira-space/internal/execcmd/run.go:62"}}
{"module": "apps/kira-space/internal/execrules", "features": [{"phrase": "exec rule policy (allow, ask, deny)", "role": "owns"}, {"phrase": "http host allow rule", "role": "calls"}], "evidence": {"exec rule policy (allow, ask, deny)": "apps/kira-space/internal/execrules/rules.go:234"}}
{"module": "apps/kira-space/internal/filehandlers", "features": [{"phrase": "default file handler registration", "role": "owns"}], "evidence": {"default file handler registration": "apps/kira-space/internal/filehandlers/filehandlers.go:125"}}
{"module": "apps/kira-space/internal/filetypes", "features": [{"phrase": "file type extension registry", "role": "owns"}], "evidence": {"file type extension registry": "apps/kira-space/internal/filetypes/filetypes.go:130"}}
{"module": "apps/kira-space/internal/flows/adeflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/agentflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/apiflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/appflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/captureflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/claudeflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/configflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/configsyncflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/dbflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/dbmcpflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/dockerflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/gitflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/githostflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/grpcflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/harnessflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/httpflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/journeyflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/llmpromptsflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/mobileflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/notifyflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/promptflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/proofflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/repoflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/reviewflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/termflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/usageflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/flows/windowflow", "features": [], "evidence": {}}
{"module": "apps/kira-space/tools/gendoctypes", "features": [{"phrase": "generated block splice into file", "role": "owns"}], "evidence": {"generated block splice into file": "apps/kira-space/tools/gendoctypes/main.go:64"}}
```

Vocab after I1 (`p825/vocab.txt`):

```
agent sandbox tool denials
byte-budget lru cache
clipboard copy and read
coalesce in-flight calls
config file edit (read-modify-save with conflict retry)
config folder store (list read save hash watch)
debounce and throttle
dialog and modal surface
dom event listener
error to ipc code mapping
in-process event bus
file watching
git diff and patch
id generation
in-memory ts cache
list virtualization
local storage sync
loopback mcp http server
monaco edit keys and undoable replace
number date size formatting
path match and glob
polling timer
go string quote and escape
retry with backoff
run git command
spawn a process
studio view runtime (connection gate, runtime and page stores)
supervised process run (own session, timeout, graceful cancel)
yaml edit keeping comments
tree model
markdown render
sql query build
studio view shell
config validation
file to db projection
delete or patch record
save record
desktop app startup
single-instance lock
composition root wiring
process tree memory measure
db op scheduler (run, cancel, list running ops)
per-connection rate throttle
live adapter connect and teardown
cached db page read
agent task board
workflow run engine
agent session tracker
task branch rebase run
workflow step library
journaled multi-file write with rollback
agent api request send under policy
api variable substitution
http host allow rule
desktop notification routing
agent usage limit tracking
postman import
gated secret reveal
secret value masking in output
app menu template
native file dialog
window tab persistence and move
git window connection registry
cli locate and version probe
ttl result cache
code search over repo files
file write with base-hash conflict
repo import
app home paths and layout
shared config pull from git
three-way config merge
db connection lifecycle (connect, disconnect, test)
datagrip connection import
macos keychain password read
mcp tool call audit log
db mcp tool server
agent approval broker
statement permission gate
external editor launch
db page and count cache with generations
agent shell command parse (no eval)
command effect classification
exec rule policy (allow, ask, deny)
default file handler registration
file type extension registry
generated block splice into file
```

## Unit I2

Audit: `{"unit":"I2","agent":"aaf8b163a757dd852","fresh":127355,"total":2403711,"steps":20,"model":"claude-opus-5-5","seconds":130,"codegraph":4,"forbidden":[],"cards":51,"lines":51,"missing":[],"extra":[],"dup":[],"families":0}`

Output (`p825/units/I2.jsonl`):

```jsonl
{"module": "apps/kira-space/internal/gitaskpass", "features": [{"phrase": "git credential prompt broker", "role": "owns"}, {"phrase": "private unix socket listener", "role": "calls"}], "evidence": {"git credential prompt broker": "apps/kira-space/internal/gitaskpass/broker.go:54"}}
{"module": "apps/kira-space/internal/gitclient", "features": [{"phrase": "run git command", "role": "owns"}, {"phrase": "git error classification", "role": "owns"}, {"phrase": "git repo change watch", "role": "owns"}, {"phrase": "cli locate and version probe", "role": "calls"}], "evidence": {"run git command": "apps/kira-space/internal/gitclient/runner.go:175", "git error classification": "apps/kira-space/internal/gitclient/errors.go:82", "git repo change watch": "apps/kira-space/internal/gitclient/watcher.go:101"}}
{"module": "apps/kira-space/internal/gitclient/catfile", "features": [{"phrase": "persistent git cat-file session", "role": "owns"}, {"phrase": "run git command", "role": "calls"}], "evidence": {"persistent git cat-file session": "apps/kira-space/internal/gitclient/catfile/session.go:206"}}
{"module": "apps/kira-space/internal/gitclient/logsession", "features": [{"phrase": "paged git log walk", "role": "owns"}, {"phrase": "run git command", "role": "calls"}, {"phrase": "git output parse and argv build", "role": "calls"}], "evidence": {"paged git log walk": "apps/kira-space/internal/gitclient/logsession/session.go:89"}}
{"module": "apps/kira-space/internal/gitclient/porcelain", "features": [{"phrase": "git output parse and argv build", "role": "owns"}, {"phrase": "git diff and patch", "role": "owns"}], "evidence": {"git output parse and argv build": "apps/kira-space/internal/gitclient/porcelain/log.go:54", "git diff and patch": "apps/kira-space/internal/gitclient/porcelain/diff.go:129"}}
{"module": "apps/kira-space/internal/gitcred", "features": [{"phrase": "git credential prompt relay", "role": "owns"}, {"phrase": "id generation", "role": "calls"}], "evidence": {"git credential prompt relay": "apps/kira-space/internal/gitcred/relay.go:76"}}
{"module": "apps/kira-space/internal/githost", "features": [{"phrase": "code host provider registry", "role": "owns"}], "evidence": {"code host provider registry": "apps/kira-space/internal/githost/registry.go:23"}}
{"module": "apps/kira-space/internal/githost/azure", "features": [{"phrase": "code host provider via cli", "role": "owns"}, {"phrase": "code host link parse", "role": "owns"}, {"phrase": "cli locate and version probe", "role": "calls"}, {"phrase": "spawn a process", "role": "calls"}], "evidence": {"code host provider via cli": "apps/kira-space/internal/githost/azure/provider.go:36", "code host link parse": "apps/kira-space/internal/githost/azure/links.go:112"}}
{"module": "apps/kira-space/internal/githost/github", "features": [{"phrase": "code host provider via cli", "role": "owns"}, {"phrase": "code host link parse", "role": "owns"}, {"phrase": "cli locate and version probe", "role": "calls"}, {"phrase": "supervised process run", "role": "calls"}], "evidence": {"code host provider via cli": "apps/kira-space/internal/githost/github/provider.go:42", "code host link parse": "apps/kira-space/internal/githost/github/links.go:23"}}
{"module": "apps/kira-space/internal/githost/providers", "features": [{"phrase": "code host provider registry", "role": "calls"}], "evidence": {}}
{"module": "apps/kira-space/internal/gitops", "features": [{"phrase": "git write op argv build", "role": "owns"}, {"phrase": "git error classification", "role": "owns"}, {"phrase": "git progress parse", "role": "owns"}, {"phrase": "git in-progress operation detect", "role": "owns"}], "evidence": {"git write op argv build": "apps/kira-space/internal/gitops/branch.go:5", "git error classification": "apps/kira-space/internal/gitops/errors.go:128", "git progress parse": "apps/kira-space/internal/gitops/progress.go:33", "git in-progress operation detect": "apps/kira-space/internal/gitops/conflict.go:30"}}
{"module": "apps/kira-space/internal/gitpath", "features": [{"phrase": "git path unicode normalize", "role": "owns"}], "evidence": {"git path unicode normalize": "apps/kira-space/internal/gitpath/gitpath.go:15"}}
{"module": "apps/kira-space/internal/gitpreflight", "features": [{"phrase": "git op preflight classification", "role": "owns"}, {"phrase": "git in-progress operation detect", "role": "owns"}, {"phrase": "git status summary", "role": "owns"}], "evidence": {"git op preflight classification": "apps/kira-space/internal/gitpreflight/checkout.go:60", "git in-progress operation detect": "apps/kira-space/internal/gitpreflight/operation.go:86", "git status summary": "apps/kira-space/internal/gitpreflight/status.go:66"}}
{"module": "apps/kira-space/internal/gitprepare", "features": [{"phrase": "user shell script run", "role": "owns"}, {"phrase": "supervised process run", "role": "calls"}], "evidence": {"user shell script run": "apps/kira-space/internal/gitprepare/runner.go:60"}}
{"module": "apps/kira-space/internal/gitreview", "features": [{"phrase": "branch review base resolution", "role": "owns"}, {"phrase": "review comment store", "role": "owns"}, {"phrase": "line range projection across diff", "role": "owns"}, {"phrase": "id generation", "role": "calls"}], "evidence": {"branch review base resolution": "apps/kira-space/internal/gitreview/resolve.go:118", "review comment store": "apps/kira-space/internal/gitreview/comments.go:47", "line range projection across diff": "apps/kira-space/internal/gitreview/project.go:11"}}
{"module": "apps/kira-space/internal/gitreview/migrations", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/gitrpc", "features": [{"phrase": "git ipc method table", "role": "owns"}, {"phrase": "git repo session registry", "role": "calls"}, {"phrase": "error to ipc code mapping", "role": "calls"}], "evidence": {"git ipc method table": "apps/kira-space/internal/gitrpc/handlers.go:54"}}
{"module": "apps/kira-space/internal/gitsearch", "features": [{"phrase": "git commit search", "role": "owns"}, {"phrase": "run git command", "role": "calls"}], "evidence": {"git commit search": "apps/kira-space/internal/gitsearch/scan.go:60"}}
{"module": "apps/kira-space/internal/gitsession", "features": [{"phrase": "git repo session registry", "role": "owns"}, {"phrase": "git auto fetch", "role": "owns"}, {"phrase": "change request sync", "role": "owns"}, {"phrase": "git op run with preflight", "role": "owns"}], "evidence": {"git repo session registry": "apps/kira-space/internal/gitsession/registry.go:90", "git auto fetch": "apps/kira-space/internal/gitsession/autofetch.go:75", "change request sync": "apps/kira-space/internal/gitsession/crsync.go:115", "git op run with preflight": "apps/kira-space/internal/gitsession/ops.go:382"}}
{"module": "apps/kira-space/internal/gitstore", "features": [{"phrase": "columnar commit store and chunk pack", "role": "owns"}], "evidence": {"columnar commit store and chunk pack": "apps/kira-space/internal/gitstore/store.go:34"}}
{"module": "apps/kira-space/internal/graphplane", "features": [{"phrase": "credit-gated chunk stream", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "calls"}], "evidence": {"credit-gated chunk stream": "apps/kira-space/internal/graphplane/plane.go:82"}}
{"module": "apps/kira-space/internal/grpcclient", "features": [{"phrase": "grpc call client", "role": "owns"}, {"phrase": "grpc schema resolve and cache", "role": "owns"}, {"phrase": "coalesce in-flight calls", "role": "calls"}, {"phrase": "byte-budget lru cache", "role": "calls"}], "evidence": {"grpc call client": "apps/kira-space/internal/grpcclient/call.go:115", "grpc schema resolve and cache": "apps/kira-space/internal/grpcclient/descriptors.go:246"}}
{"module": "apps/kira-space/internal/httpclient", "features": [{"phrase": "outbound http request send", "role": "owns"}], "evidence": {"outbound http request send": "apps/kira-space/internal/httpclient/client.go:220"}}
{"module": "apps/kira-space/internal/imageclip", "features": [{"phrase": "native image clipboard write", "role": "owns"}], "evidence": {"native image clipboard write": "apps/kira-space/internal/imageclip/imageclip_darwin.go:70"}}
{"module": "apps/kira-space/internal/keptvars", "features": [{"phrase": "kept variable store with ttl expiry", "role": "owns"}, {"phrase": "secret value masking in output", "role": "owns"}], "evidence": {"kept variable store with ttl expiry": "apps/kira-space/internal/keptvars/store.go:186", "secret value masking in output": "apps/kira-space/internal/keptvars/forms.go:122"}}
{"module": "apps/kira-space/internal/lannet", "features": [{"phrase": "trusted lan network detect", "role": "owns"}], "evidence": {"trusted lan network detect": "apps/kira-space/internal/lannet/lannet.go:42"}}
{"module": "apps/kira-space/internal/localauth", "features": [{"phrase": "gated secret reveal", "role": "owns"}, {"phrase": "os owner authentication prompt", "role": "owns"}], "evidence": {"gated secret reveal": "apps/kira-space/internal/localauth/localauth.go:88", "os owner authentication prompt": "apps/kira-space/internal/localauth/evaluate_darwin.go:66"}}
{"module": "apps/kira-space/internal/mask", "features": [{"phrase": "pii column masking", "role": "owns"}], "evidence": {"pii column masking": "apps/kira-space/internal/mask/mask.go:58"}}
{"module": "apps/kira-space/internal/maskreview", "features": [{"phrase": "unmasked column review", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "calls"}], "evidence": {"unmasked column review": "apps/kira-space/internal/maskreview/service.go:337"}}
{"module": "apps/kira-space/internal/maskrules", "features": [{"phrase": "mask rule store", "role": "owns"}, {"phrase": "pii column masking", "role": "calls"}, {"phrase": "config folder store", "role": "calls"}], "evidence": {"mask rule store": "apps/kira-space/internal/maskrules/service.go:49"}}
{"module": "apps/kira-space/internal/mcpauth", "features": [{"phrase": "mcp bearer token mint and verify", "role": "owns"}], "evidence": {"mcp bearer token mint and verify": "apps/kira-space/internal/mcpauth/token.go:32"}}
{"module": "apps/kira-space/internal/mobileterm", "features": [{"phrase": "phone terminal websocket bridge", "role": "owns"}, {"phrase": "terminal output replay ring", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "calls"}], "evidence": {"phone terminal websocket bridge": "apps/kira-space/internal/mobileterm/serve.go:38", "terminal output replay ring": "apps/kira-space/internal/mobileterm/ring.go:24"}}
{"module": "apps/kira-space/internal/mobileweb", "features": [{"phrase": "mobile web server on lan", "role": "owns"}, {"phrase": "mobile device pairing", "role": "owns"}, {"phrase": "mobile event stream hub", "role": "owns"}, {"phrase": "agent approval broker", "role": "calls"}], "evidence": {"mobile web server on lan": "apps/kira-space/internal/mobileweb/server.go:116", "mobile device pairing": "apps/kira-space/internal/mobileweb/pairing.go:81", "mobile event stream hub": "apps/kira-space/internal/mobileweb/events.go:77"}}
{"module": "apps/kira-space/internal/openedfiles", "features": [{"phrase": "external file open to tabs", "role": "owns"}, {"phrase": "debounce and throttle", "role": "owns"}], "evidence": {"external file open to tabs": "apps/kira-space/internal/openedfiles/openedfiles.go:172", "debounce and throttle": "apps/kira-space/internal/openedfiles/coalesce.go:35"}}
{"module": "apps/kira-space/internal/oplog", "features": [{"phrase": "operation log", "role": "owns"}, {"phrase": "git spawn recording", "role": "owns"}, {"phrase": "id generation", "role": "calls"}], "evidence": {"operation log": "apps/kira-space/internal/oplog/log.go:145", "git spawn recording": "apps/kira-space/internal/oplog/runner.go:26"}}
{"module": "apps/kira-space/internal/page", "features": [{"phrase": "columnar page codec and builders", "role": "owns"}], "evidence": {"columnar page codec and builders": "apps/kira-space/internal/page/builder.go:137"}}
{"module": "apps/kira-space/internal/postman", "features": [{"phrase": "postman import", "role": "owns"}, {"phrase": "postman export", "role": "owns"}], "evidence": {"postman import": "apps/kira-space/internal/postman/parse.go:28", "postman export": "apps/kira-space/internal/postman/write.go:20"}}
{"module": "apps/kira-space/internal/preconnect", "features": [{"phrase": "pre-connect process supervisor", "role": "owns"}, {"phrase": "supervised process run", "role": "owns"}], "evidence": {"pre-connect process supervisor": "apps/kira-space/internal/preconnect/supervisor.go:149", "supervised process run": "apps/kira-space/internal/preconnect/supervisor.go:473"}}
{"module": "apps/kira-space/internal/proof", "features": [{"phrase": "validation proof session review", "role": "owns"}, {"phrase": "image format check", "role": "owns"}], "evidence": {"validation proof session review": "apps/kira-space/internal/proof/service.go:235", "image format check": "apps/kira-space/internal/proof/image.go:78"}}
{"module": "apps/kira-space/internal/queryplan", "features": [{"phrase": "explain plan normalize", "role": "owns"}], "evidence": {"explain plan normalize": "apps/kira-space/internal/queryplan/parse.go:53"}}
{"module": "apps/kira-space/internal/repocfg", "features": [{"phrase": "repo settings store", "role": "owns"}, {"phrase": "config folder store", "role": "calls"}, {"phrase": "config file edit (read-modify-save with conflict retry)", "role": "calls"}, {"phrase": "error to ipc code mapping", "role": "calls"}], "evidence": {"repo settings store": "apps/kira-space/internal/repocfg/store.go:93"}}
{"module": "apps/kira-space/internal/sessionrestore", "features": [{"phrase": "restart session restore offers", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "calls"}], "evidence": {"restart session restore offers": "apps/kira-space/internal/sessionrestore/sessionrestore.go:163"}}
{"module": "apps/kira-space/internal/storage", "features": [{"phrase": "sqlite db open and migrate", "role": "owns"}], "evidence": {"sqlite db open and migrate": "apps/kira-space/internal/storage/db.go:26"}}
{"module": "apps/kira-space/internal/storage/migrations", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/storage/model", "features": [], "evidence": {}}
{"module": "apps/kira-space/internal/storage/repos", "features": [{"phrase": "save record", "role": "owns"}, {"phrase": "delete or patch record", "role": "owns"}, {"phrase": "sql query build", "role": "calls"}], "evidence": {"save record": "apps/kira-space/internal/storage/repos/adeartifact.go:68", "delete or patch record": "apps/kira-space/internal/storage/repos/adeartifact.go:120"}}
{"module": "apps/kira-space/internal/tableref", "features": [{"phrase": "mcp table allow list", "role": "owns"}], "evidence": {"mcp table allow list": "apps/kira-space/internal/tableref/tableref.go:224"}}
{"module": "apps/kira-space/internal/taskfiles", "features": [{"phrase": "task file submit pipeline", "role": "owns"}, {"phrase": "unified text diff", "role": "owns"}, {"phrase": "yaml edit keeping comments", "role": "calls"}, {"phrase": "validation proof session review", "role": "calls"}], "evidence": {"task file submit pipeline": "apps/kira-space/internal/taskfiles/submit.go:140", "unified text diff": "apps/kira-space/internal/taskfiles/diff.go:12"}}
{"module": "apps/kira-space/internal/taskfiles/store", "features": [{"phrase": "content-addressed blob store", "role": "owns"}, {"phrase": "task folder file store", "role": "owns"}], "evidence": {"content-addressed blob store": "apps/kira-space/internal/taskfiles/store/blobs.go:48", "task folder file store": "apps/kira-space/internal/taskfiles/store/local.go:97"}}
{"module": "apps/kira-space/internal/tree", "features": [{"phrase": "db tree metadata cache", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "calls"}], "evidence": {"db tree metadata cache": "apps/kira-space/internal/tree/service.go:173"}}
{"module": "apps/kira-space/internal/updates", "features": [{"phrase": "tracked item update diff", "role": "owns"}], "evidence": {"tracked item update diff": "apps/kira-space/internal/updates/diff.go:19"}}
```

Vocab after I2 (`p825/vocab.txt`):

```
agent sandbox tool denials
byte-budget lru cache
clipboard copy and read
coalesce in-flight calls
config file edit (read-modify-save with conflict retry)
config folder store (list read save hash watch)
debounce and throttle
dialog and modal surface
dom event listener
error to ipc code mapping
in-process event bus
file watching
git diff and patch
id generation
in-memory ts cache
list virtualization
local storage sync
loopback mcp http server
monaco edit keys and undoable replace
number date size formatting
path match and glob
polling timer
go string quote and escape
retry with backoff
run git command
spawn a process
studio view runtime (connection gate, runtime and page stores)
supervised process run (own session, timeout, graceful cancel)
yaml edit keeping comments
tree model
markdown render
sql query build
studio view shell
config validation
file to db projection
delete or patch record
save record
desktop app startup
single-instance lock
composition root wiring
process tree memory measure
db op scheduler (run, cancel, list running ops)
per-connection rate throttle
live adapter connect and teardown
cached db page read
agent task board
workflow run engine
agent session tracker
task branch rebase run
workflow step library
journaled multi-file write with rollback
agent api request send under policy
api variable substitution
http host allow rule
desktop notification routing
agent usage limit tracking
postman import
gated secret reveal
secret value masking in output
app menu template
native file dialog
window tab persistence and move
git window connection registry
cli locate and version probe
ttl result cache
code search over repo files
file write with base-hash conflict
repo import
app home paths and layout
shared config pull from git
three-way config merge
db connection lifecycle (connect, disconnect, test)
datagrip connection import
macos keychain password read
mcp tool call audit log
db mcp tool server
agent approval broker
statement permission gate
external editor launch
db page and count cache with generations
agent shell command parse (no eval)
command effect classification
exec rule policy (allow, ask, deny)
default file handler registration
file type extension registry
generated block splice into file
git credential prompt broker
private unix socket listener
git error classification
git repo change watch
persistent git cat-file session
paged git log walk
git output parse and argv build
git credential prompt relay
code host provider registry
code host provider via cli
code host link parse
supervised process run
git write op argv build
git progress parse
git in-progress operation detect
git path unicode normalize
git op preflight classification
git status summary
user shell script run
branch review base resolution
review comment store
line range projection across diff
git ipc method table
git repo session registry
git commit search
git auto fetch
change request sync
git op run with preflight
columnar commit store and chunk pack
credit-gated chunk stream
grpc call client
grpc schema resolve and cache
outbound http request send
native image clipboard write
kept variable store with ttl expiry
trusted lan network detect
os owner authentication prompt
pii column masking
unmasked column review
mask rule store
config folder store
mcp bearer token mint and verify
phone terminal websocket bridge
terminal output replay ring
mobile web server on lan
mobile device pairing
mobile event stream hub
external file open to tabs
operation log
git spawn recording
columnar page codec and builders
postman export
pre-connect process supervisor
validation proof session review
image format check
explain plan normalize
repo settings store
restart session restore offers
sqlite db open and migrate
mcp table allow list
task file submit pipeline
unified text diff
content-addressed blob store
task folder file store
db tree metadata cache
tracked item update diff
```

## Unit I3

Audit: `{"unit":"I3","agent":"a180f334e5a4f8f7f","fresh":174610,"total":4231613,"steps":29,"model":"claude-opus-5-5","seconds":169,"codegraph":8,"forbidden":[],"cards":67,"lines":67,"missing":[],"extra":[],"dup":[],"families":0}`

Output (`p825/units/I3.jsonl`):

```jsonl
{"module": "internal/agentcfg", "features": [{"phrase": "agent settings file store", "role": "owns"}, {"phrase": "agent launch settings prepare", "role": "owns"}, {"phrase": "config folder store (list read save hash watch)", "role": "calls"}, {"phrase": "agent settings render per provider", "role": "calls"}], "evidence": {"agent settings file store": "internal/agentcfg/store.go:172", "agent launch settings prepare": "internal/agentcfg/prepare.go:58"}}
{"module": "internal/agentctx", "features": [{"phrase": "agent context file store", "role": "owns"}, {"phrase": "config folder store (list read save hash watch)", "role": "calls"}], "evidence": {"agent context file store": "internal/agentctx/store.go:108"}}
{"module": "internal/agentmcp", "features": [{"phrase": "agent run mcp tool server", "role": "owns"}, {"phrase": "loopback mcp http server", "role": "calls"}, {"phrase": "mcp bearer token mint and verify", "role": "calls"}], "evidence": {"agent run mcp tool server": "internal/agentmcp/mcp.go:507"}}
{"module": "internal/agentport", "features": [{"phrase": "agent config import and export", "role": "owns"}, {"phrase": "agent config backup and restore", "role": "owns"}, {"phrase": "yaml edit keeping comments", "role": "calls"}], "evidence": {"agent config import and export": "internal/agentport/import.go:364", "agent config backup and restore": "internal/agentport/backups.go:122"}}
{"module": "internal/agentsandbox", "features": [{"phrase": "agent sandbox profile (seatbelt policy)", "role": "owns"}, {"phrase": "sandbox denial tracking", "role": "owns"}, {"phrase": "loopback connect proxy with host allowlist", "role": "owns"}, {"phrase": "agent sandbox tool denials", "role": "calls"}], "evidence": {"agent sandbox profile (seatbelt policy)": "internal/agentsandbox/policy.go:111", "sandbox denial tracking": "internal/agentsandbox/enforcer.go:85", "loopback connect proxy with host allowlist": "internal/agentsandbox/proxy.go:52"}}
{"module": "internal/appevent", "features": [{"phrase": "window event emit (signal, broadcast)", "role": "owns"}, {"phrase": "event batch coalescing", "role": "owns"}], "evidence": {"window event emit (signal, broadcast)": "internal/appevent/appevent.go:25", "event batch coalescing": "internal/appevent/coalescer.go:32"}}
{"module": "internal/approvals", "features": [{"phrase": "agent approval broker", "role": "owns"}, {"phrase": "desktop notification routing", "role": "calls"}], "evidence": {"agent approval broker": "internal/approvals/queue.go:169"}}
{"module": "internal/appsettings", "features": [{"phrase": "app settings sections (validate, read, upsert)", "role": "owns"}, {"phrase": "settings leaf table store", "role": "calls"}], "evidence": {"app settings sections (validate, read, upsert)": "internal/appsettings/repo.go:37"}}
{"module": "internal/appstorage", "features": [{"phrase": "window tab persistence and move", "role": "owns"}, {"phrase": "window record store", "role": "owns"}, {"phrase": "sql query build", "role": "calls"}], "evidence": {"window tab persistence and move": "internal/appstorage/tabs.go:97", "window record store": "internal/appstorage/window.go:190"}}
{"module": "internal/appupdate", "features": [{"phrase": "app update check and install", "role": "owns"}, {"phrase": "release step planning (install stepping)", "role": "calls"}, {"phrase": "coalesce in-flight calls", "role": "calls"}, {"phrase": "supervised process run (own session, timeout, graceful cancel)", "role": "calls"}], "evidence": {"app update check and install": "internal/appupdate/install.go:92"}}
{"module": "internal/bytelru", "features": [{"phrase": "byte-budget lru cache", "role": "owns"}], "evidence": {"byte-budget lru cache": "internal/bytelru/bytelru.go:40"}}
{"module": "internal/configfs", "features": [{"phrase": "config folder store (list read save hash watch)", "role": "owns"}, {"phrase": "config file edit (read-modify-save with conflict retry)", "role": "owns"}, {"phrase": "yaml edit keeping comments", "role": "owns"}, {"phrase": "config secret and env reference resolve", "role": "owns"}], "evidence": {"config folder store (list read save hash watch)": "internal/configfs/folder.go:124", "config file edit (read-modify-save with conflict retry)": "internal/configfs/folder.go:157", "yaml edit keeping comments": "internal/configfs/edit.go:24", "config secret and env reference resolve": "internal/configfs/resolve.go:38"}}
{"module": "internal/credshape", "features": [{"phrase": "credential shape detect", "role": "owns"}], "evidence": {"credential shape detect": "internal/credshape/credshape.go:21"}}
{"module": "internal/desknotify", "features": [{"phrase": "os desktop notification post", "role": "owns"}], "evidence": {"os desktop notification post": "internal/desknotify/wails.go:27"}}
{"module": "internal/docker", "features": [{"phrase": "docker engine endpoint resolve (context, tls)", "role": "owns"}, {"phrase": "container log, stats and exec streams", "role": "owns"}, {"phrase": "container restore after engine restart", "role": "owns"}, {"phrase": "container edit and recreate", "role": "owns"}], "evidence": {"docker engine endpoint resolve (context, tls)": "internal/docker/endpoint.go:231", "container log, stats and exec streams": "internal/docker/logs.go:202", "container restore after engine restart": "internal/docker/restore_tracker.go:87", "container edit and recreate": "internal/docker/edit_apply.go:567"}}
{"module": "internal/embedded", "features": [{"phrase": "embedded server lifecycle", "role": "owns"}], "evidence": {"embedded server lifecycle": "internal/embedded/embedded.go:84"}}
{"module": "internal/filelock", "features": [{"phrase": "exclusive advisory file lock", "role": "owns"}], "evidence": {"exclusive advisory file lock": "internal/filelock/filelock.go:11"}}
{"module": "internal/fileservice", "features": [{"phrase": "file read and write seam (policy, atomic write)", "role": "owns"}, {"phrase": "file watching", "role": "calls"}], "evidence": {"file read and write seam (policy, atomic write)": "internal/fileservice/write.go:224"}}
{"module": "internal/fswatch", "features": [{"phrase": "file watching", "role": "owns"}, {"phrase": "go event debounce", "role": "owns"}], "evidence": {"file watching": "internal/fswatch/fswatch.go:59", "go event debounce": "internal/fswatch/debounce.go:23"}}
{"module": "internal/gitremote", "features": [{"phrase": "git remote url normalize", "role": "owns"}], "evidence": {"git remote url normalize": "internal/gitremote/gitremote.go:12"}}
{"module": "internal/harness", "features": [{"phrase": "agent provider registry", "role": "owns"}, {"phrase": "agent hook event queue", "role": "owns"}, {"phrase": "cli locate and version probe", "role": "owns"}, {"phrase": "agent sandbox tool denials", "role": "owns"}], "evidence": {"agent provider registry": "internal/harness/harness.go:60", "agent hook event queue": "internal/harness/eventqueue.go:96", "cli locate and version probe": "internal/harness/locate.go:72", "agent sandbox tool denials": "internal/harness/sandbox.go:34"}}
{"module": "internal/harness/agentsvc", "features": [{"phrase": "agent provider registry", "role": "calls"}], "evidence": {}}
{"module": "internal/harness/claude", "features": [{"phrase": "agent cli headless run", "role": "owns"}, {"phrase": "agent settings render per provider", "role": "owns"}, {"phrase": "user mcp server list via agent cli", "role": "owns"}, {"phrase": "cli locate and version probe", "role": "calls"}], "evidence": {"agent cli headless run": "internal/harness/claude/headless.go:176", "agent settings render per provider": "internal/harness/claude/settings.go:73", "user mcp server list via agent cli": "internal/harness/claude/usermcp.go:103"}}
{"module": "internal/harness/claude/hooks", "features": [{"phrase": "agent hook event server", "role": "owns"}, {"phrase": "private unix socket listener", "role": "calls"}], "evidence": {"agent hook event server": "internal/harness/claude/hooks/agenthooks.go:42"}}
{"module": "internal/harness/claude/mcpinstall", "features": [{"phrase": "mcp server install via agent cli", "role": "owns"}], "evidence": {"mcp server install via agent cli": "internal/harness/claude/mcpinstall/install.go:146"}}
{"module": "internal/harness/opencode", "features": [{"phrase": "agent cli headless run", "role": "owns"}, {"phrase": "agent settings render per provider", "role": "owns"}, {"phrase": "user mcp server list via agent cli", "role": "owns"}, {"phrase": "cli locate and version probe", "role": "calls"}], "evidence": {"agent cli headless run": "internal/harness/opencode/headless.go:250", "agent settings render per provider": "internal/harness/opencode/settings.go:44", "user mcp server list via agent cli": "internal/harness/opencode/usermcp.go:109"}}
{"module": "internal/harness/opencode/hooks", "features": [{"phrase": "agent hook event server", "role": "owns"}, {"phrase": "private unix socket listener", "role": "calls"}], "evidence": {"agent hook event server": "internal/harness/opencode/hooks/server.go:65"}}
{"module": "internal/harness/providers", "features": [{"phrase": "agent provider registry", "role": "calls"}], "evidence": {}}
{"module": "internal/ids", "features": [{"phrase": "id generation", "role": "owns"}], "evidence": {"id generation": "internal/ids/ids.go:28"}}
{"module": "internal/ipcerr", "features": [{"phrase": "error to ipc code mapping", "role": "owns"}], "evidence": {"error to ipc code mapping": "internal/ipcerr/errors.go:52"}}
{"module": "internal/jsonx", "features": [], "evidence": {}}
{"module": "internal/keepawake", "features": [{"phrase": "keep awake power assertion", "role": "owns"}], "evidence": {"keep awake power assertion": "internal/keepawake/keepawake.go:43"}}
{"module": "internal/kirapaths", "features": [{"phrase": "app home paths and layout", "role": "owns"}], "evidence": {"app home paths and layout": "internal/kirapaths/paths.go:12"}}
{"module": "internal/kiraschema", "features": [], "evidence": {}}
{"module": "internal/kiratime", "features": [{"phrase": "iso time format and parse", "role": "owns"}], "evidence": {"iso time format and parse": "internal/kiratime/time.go:16"}}
{"module": "internal/linewriter", "features": [{"phrase": "byte stream line split", "role": "owns"}], "evidence": {"byte stream line split": "internal/linewriter/linewriter.go:24"}}
{"module": "internal/llmprompts", "features": [{"phrase": "llm prompt registry and override store", "role": "owns"}, {"phrase": "prompt template render", "role": "owns"}], "evidence": {"llm prompt registry and override store": "internal/llmprompts/store.go:289", "prompt template render": "internal/llmprompts/render.go:28"}}
{"module": "internal/llmprompts/cmd/checkprompts", "features": [{"phrase": "prompt copy and style check", "role": "owns"}], "evidence": {"prompt copy and style check": "internal/llmprompts/cmd/checkprompts/main.go:38"}}
{"module": "internal/llmprompts/cmd/promptsizes", "features": [{"phrase": "prompt size budget report", "role": "owns"}], "evidence": {"prompt size budget report": "internal/llmprompts/cmd/promptsizes/main.go:29"}}
{"module": "internal/localsock", "features": [{"phrase": "private unix socket listener", "role": "owns"}], "evidence": {"private unix socket listener": "internal/localsock/localsock.go:47"}}
{"module": "internal/logging", "features": [{"phrase": "daily rolling log file", "role": "owns"}], "evidence": {"daily rolling log file": "internal/logging/log.go:50"}}
{"module": "internal/loginshell", "features": [{"phrase": "login shell argv build", "role": "owns"}, {"phrase": "login shell env probe", "role": "owns"}], "evidence": {"login shell argv build": "internal/loginshell/shell.go:34", "login shell env probe": "internal/loginshell/probe.go:25"}}
{"module": "internal/mcpcall", "features": [{"phrase": "mcp tool call audit log", "role": "owns"}], "evidence": {"mcp tool call audit log": "internal/mcpcall/record.go:23"}}
{"module": "internal/mcphttp", "features": [{"phrase": "loopback mcp http server", "role": "owns"}], "evidence": {"loopback mcp http server": "internal/mcphttp/mcphttp.go:52"}}
{"module": "internal/metrics", "features": [{"phrase": "process tree memory measure", "role": "owns"}], "evidence": {"process tree memory measure": "internal/metrics/sampler.go:67"}}
{"module": "internal/notify", "features": [{"phrase": "in-process event bus", "role": "owns"}, {"phrase": "ordered pending queue", "role": "owns"}], "evidence": {"in-process event bus": "internal/notify/notify.go:37", "ordered pending queue": "internal/notify/ordered.go:54"}}
{"module": "internal/pairing", "features": [{"phrase": "pending approval broker (fifo, timeout, approve/deny)", "role": "owns"}, {"phrase": "mcp bearer token mint and verify", "role": "calls"}, {"phrase": "desktop notification routing", "role": "calls"}], "evidence": {"pending approval broker (fifo, timeout, approve/deny)": "internal/pairing/pairing.go:134"}}
{"module": "internal/palette", "features": [{"phrase": "color palette names and validation", "role": "owns"}], "evidence": {"color palette names and validation": "internal/palette/palette.go:79"}}
{"module": "internal/procgroup", "features": [{"phrase": "supervised process run (own session, timeout, graceful cancel)", "role": "owns"}], "evidence": {"supervised process run (own session, timeout, graceful cancel)": "internal/procgroup/session.go:38"}}
{"module": "internal/procroots", "features": [{"phrase": "process root tracking", "role": "owns"}], "evidence": {"process root tracking": "internal/procroots/procroots.go:19"}}
{"module": "internal/prompts", "features": [{"phrase": "desktop notification routing", "role": "owns"}, {"phrase": "os desktop notification post", "role": "calls"}], "evidence": {"desktop notification routing": "internal/prompts/router.go:196"}}
{"module": "internal/releaseline", "features": [{"phrase": "release step planning (install stepping)", "role": "owns"}], "evidence": {"release step planning (install stepping)": "internal/releaseline/releaseline.go:90"}}
{"module": "internal/runoutcome", "features": [{"phrase": "run outcome classification", "role": "owns"}], "evidence": {"run outcome classification": "internal/runoutcome/outcome.go:139"}}
{"module": "internal/scriptruns", "features": [{"phrase": "script run lifecycle (start, stop, resume)", "role": "owns"}, {"phrase": "script schedule (cron fire)", "role": "owns"}, {"phrase": "run log store", "role": "owns"}, {"phrase": "restart session restore offers", "role": "owns"}], "evidence": {"script run lifecycle (start, stop, resume)": "internal/scriptruns/preview.go:376", "script schedule (cron fire)": "internal/scriptruns/scheduler.go:65", "run log store": "internal/scriptruns/repo.go:445", "restart session restore offers": "internal/scriptruns/restore.go:243"}}
{"module": "internal/scripts", "features": [{"phrase": "script store and validation", "role": "owns"}, {"phrase": "file to db projection", "role": "owns"}, {"phrase": "config folder store (list read save hash watch)", "role": "calls"}, {"phrase": "config file edit (read-modify-save with conflict retry)", "role": "calls"}], "evidence": {"script store and validation": "internal/scripts/loader.go:173", "file to db projection": "internal/scripts/repo.go:275"}}
{"module": "internal/secrets", "features": [{"phrase": "secret encryption with keychain key", "role": "owns"}, {"phrase": "secret value masking in output", "role": "owns"}, {"phrase": "secret row store", "role": "owns"}], "evidence": {"secret encryption with keychain key": "internal/secrets/cipher.go:85", "secret value masking in output": "internal/secrets/mask.go:50", "secret row store": "internal/secrets/store.go:28"}}
{"module": "internal/shell", "features": [{"phrase": "app menu template", "role": "owns"}, {"phrase": "app quit confirmation with flush", "role": "owns"}, {"phrase": "window open and bounds restore", "role": "owns"}, {"phrase": "native file dialog", "role": "owns"}], "evidence": {"app menu template": "internal/shell/menu.go:25", "app quit confirmation with flush": "internal/shell/quit.go:112", "window open and bounds restore": "internal/shell/openwindow.go:118", "native file dialog": "internal/shell/wails.go:84"}}
{"module": "internal/sqlb", "features": [{"phrase": "sql query build", "role": "owns"}, {"phrase": "settings leaf table store", "role": "owns"}, {"phrase": "sort order reindex", "role": "owns"}], "evidence": {"sql query build": "internal/sqlb/run.go:29", "settings leaf table store": "internal/sqlb/leaves.go:65", "sort order reindex": "internal/sqlb/sortorder.go:63"}}
{"module": "internal/sqlitex", "features": [{"phrase": "sqlite db open and migrate", "role": "owns"}], "evidence": {"sqlite db open and migrate": "internal/sqlitex/sqlitex.go:116"}}
{"module": "internal/startupfail", "features": [{"phrase": "startup failure alert", "role": "owns"}], "evidence": {"startup failure alert": "internal/startupfail/report.go:76"}}
{"module": "internal/terminal", "features": [{"phrase": "pty terminal session", "role": "owns"}, {"phrase": "terminal move between windows (hold, adopt)", "role": "owns"}, {"phrase": "event batch coalescing", "role": "calls"}], "evidence": {"pty terminal session": "internal/terminal/session.go:367", "terminal move between windows (hold, adopt)": "internal/terminal/move.go:69"}}
{"module": "internal/termtext", "features": [{"phrase": "terminal escape strip and tail", "role": "owns"}], "evidence": {"terminal escape strip and tail": "internal/termtext/termtext.go:13"}}
{"module": "internal/textloss", "features": [{"phrase": "rewrite protected token loss check", "role": "owns"}], "evidence": {"rewrite protected token loss check": "internal/textloss/textloss.go:26"}}
{"module": "internal/tokenauth", "features": [{"phrase": "mcp bearer token mint and verify", "role": "owns"}], "evidence": {"mcp bearer token mint and verify": "internal/tokenauth/tokenauth.go:18"}}
{"module": "internal/toolexec", "features": [{"phrase": "bounded local tool run", "role": "owns"}, {"phrase": "cli locate and version probe", "role": "owns"}, {"phrase": "supervised process run (own session, timeout, graceful cancel)", "role": "calls"}], "evidence": {"bounded local tool run": "internal/toolexec/exec.go:99", "cli locate and version probe": "internal/toolexec/exec.go:66"}}
{"module": "internal/windowsvc", "features": [{"phrase": "window record store", "role": "calls"}], "evidence": {}}
{"module": "internal/workerproc", "features": [{"phrase": "ndjson stdio worker process", "role": "owns"}], "evidence": {"ndjson stdio worker process": "internal/workerproc/workerproc.go:37"}}
```

Vocab after I3 (`p825/vocab.txt`):

```
agent sandbox tool denials
byte-budget lru cache
clipboard copy and read
coalesce in-flight calls
config file edit (read-modify-save with conflict retry)
config folder store (list read save hash watch)
debounce and throttle
dialog and modal surface
dom event listener
error to ipc code mapping
in-process event bus
file watching
git diff and patch
id generation
in-memory ts cache
list virtualization
local storage sync
loopback mcp http server
monaco edit keys and undoable replace
number date size formatting
path match and glob
polling timer
go string quote and escape
retry with backoff
run git command
spawn a process
studio view runtime (connection gate, runtime and page stores)
supervised process run (own session, timeout, graceful cancel)
yaml edit keeping comments
tree model
markdown render
sql query build
studio view shell
config validation
file to db projection
delete or patch record
save record
desktop app startup
single-instance lock
composition root wiring
process tree memory measure
db op scheduler (run, cancel, list running ops)
per-connection rate throttle
live adapter connect and teardown
cached db page read
agent task board
workflow run engine
agent session tracker
task branch rebase run
workflow step library
journaled multi-file write with rollback
agent api request send under policy
api variable substitution
http host allow rule
desktop notification routing
agent usage limit tracking
postman import
gated secret reveal
secret value masking in output
app menu template
native file dialog
window tab persistence and move
git window connection registry
cli locate and version probe
ttl result cache
code search over repo files
file write with base-hash conflict
repo import
app home paths and layout
shared config pull from git
three-way config merge
db connection lifecycle (connect, disconnect, test)
datagrip connection import
macos keychain password read
mcp tool call audit log
db mcp tool server
agent approval broker
statement permission gate
external editor launch
db page and count cache with generations
agent shell command parse (no eval)
command effect classification
exec rule policy (allow, ask, deny)
default file handler registration
file type extension registry
generated block splice into file
git credential prompt broker
private unix socket listener
git error classification
git repo change watch
persistent git cat-file session
paged git log walk
git output parse and argv build
git credential prompt relay
code host provider registry
code host provider via cli
code host link parse
supervised process run
git write op argv build
git progress parse
git in-progress operation detect
git path unicode normalize
git op preflight classification
git status summary
user shell script run
branch review base resolution
review comment store
line range projection across diff
git ipc method table
git repo session registry
git commit search
git auto fetch
change request sync
git op run with preflight
columnar commit store and chunk pack
credit-gated chunk stream
grpc call client
grpc schema resolve and cache
outbound http request send
native image clipboard write
kept variable store with ttl expiry
trusted lan network detect
os owner authentication prompt
pii column masking
unmasked column review
mask rule store
config folder store
mcp bearer token mint and verify
phone terminal websocket bridge
terminal output replay ring
mobile web server on lan
mobile device pairing
mobile event stream hub
external file open to tabs
operation log
git spawn recording
columnar page codec and builders
postman export
pre-connect process supervisor
validation proof session review
image format check
explain plan normalize
repo settings store
restart session restore offers
sqlite db open and migrate
mcp table allow list
task file submit pipeline
unified text diff
content-addressed blob store
task folder file store
db tree metadata cache
tracked item update diff
agent settings file store
agent launch settings prepare
agent settings render per provider
agent context file store
agent run mcp tool server
agent config import and export
agent config backup and restore
agent sandbox profile (seatbelt policy)
sandbox denial tracking
loopback connect proxy with host allowlist
window event emit (signal, broadcast)
event batch coalescing
app settings sections (validate, read, upsert)
settings leaf table store
window record store
app update check and install
release step planning (install stepping)
config secret and env reference resolve
credential shape detect
os desktop notification post
docker engine endpoint resolve (context, tls)
container log, stats and exec streams
container restore after engine restart
container edit and recreate
embedded server lifecycle
exclusive advisory file lock
file read and write seam (policy, atomic write)
go event debounce
git remote url normalize
agent provider registry
agent hook event queue
agent cli headless run
user mcp server list via agent cli
agent hook event server
mcp server install via agent cli
keep awake power assertion
iso time format and parse
byte stream line split
llm prompt registry and override store
prompt template render
prompt copy and style check
prompt size budget report
daily rolling log file
login shell argv build
login shell env probe
ordered pending queue
pending approval broker (fifo, timeout, approve/deny)
color palette names and validation
process root tracking
run outcome classification
script run lifecycle (start, stop, resume)
script schedule (cron fire)
run log store
script store and validation
secret encryption with keychain key
secret row store
app quit confirmation with flush
window open and bounds restore
sort order reindex
startup failure alert
pty terminal session
terminal move between windows (hold, adopt)
terminal escape strip and tail
rewrite protected token loss check
bounded local tool run
ndjson stdio worker process
```

## Unit I4

Audit: `{"unit":"I4","agent":"a88ae26a45d8bf8eb","fresh":136534,"total":2576918,"steps":21,"model":"claude-opus-5-5","seconds":101,"codegraph":4,"forbidden":[],"cards":14,"lines":14,"missing":[],"extra":[],"dup":[],"families":0}`

Output (`p825/units/I4.jsonl`):

```jsonl
{"module": "apps/kira-space/internal/adapters", "features": [{"phrase": "db tls setup from sslmode", "role": "owns"}, {"phrase": "db read paging with cursor token", "role": "owns"}, {"phrase": "sql identifier quoting", "role": "owns"}, {"phrase": "db connection set (per-database lru, single-flight dial)", "role": "owns"}], "evidence": {"db tls setup from sslmode": "apps/kira-space/internal/adapters/sslmode.go:8", "db read paging with cursor token": "apps/kira-space/internal/adapters/relationalpage.go:50", "sql identifier quoting": "apps/kira-space/internal/adapters/sqltext.go:26", "db connection set (per-database lru, single-flight dial)": "apps/kira-space/internal/adapters/connset.go:53"}}
{"module": "apps/kira-space/internal/adapters/awscfg", "features": [{"phrase": "db connection config build (uri or fields)", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "owns"}], "evidence": {"db connection config build (uri or fields)": "apps/kira-space/internal/adapters/awscfg/config.go:24", "error to ipc code mapping": "apps/kira-space/internal/adapters/awscfg/errors.go:25"}}
{"module": "apps/kira-space/internal/adapters/clickhouse", "features": [{"phrase": "db connection config build (uri or fields)", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "owns"}, {"phrase": "sql identifier quoting", "role": "owns"}, {"phrase": "db column type class mapping", "role": "owns"}], "evidence": {"db connection config build (uri or fields)": "apps/kira-space/internal/adapters/clickhouse/client.go:106", "error to ipc code mapping": "apps/kira-space/internal/adapters/clickhouse/errors.go:65", "sql identifier quoting": "apps/kira-space/internal/adapters/clickhouse/read.go:16", "db column type class mapping": "apps/kira-space/internal/adapters/clickhouse/read.go:68"}}
{"module": "apps/kira-space/internal/adapters/kafka", "features": [{"phrase": "db connection config build (uri or fields)", "role": "owns"}, {"phrase": "db tls setup from sslmode", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "owns"}, {"phrase": "db read paging with cursor token", "role": "owns"}], "evidence": {"db connection config build (uri or fields)": "apps/kira-space/internal/adapters/kafka/client.go:49", "db tls setup from sslmode": "apps/kira-space/internal/adapters/kafka/client.go:24", "error to ipc code mapping": "apps/kira-space/internal/adapters/kafka/errors.go:15", "db read paging with cursor token": "apps/kira-space/internal/adapters/kafka/read.go:279"}}
{"module": "apps/kira-space/internal/adapters/mariadb", "features": [{"phrase": "db connection config build (uri or fields)", "role": "calls"}], "evidence": {}}
{"module": "apps/kira-space/internal/adapters/mongo", "features": [{"phrase": "db connection config build (uri or fields)", "role": "owns"}, {"phrase": "db tls setup from sslmode", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "owns"}, {"phrase": "db read paging with cursor token", "role": "owns"}], "evidence": {"db connection config build (uri or fields)": "apps/kira-space/internal/adapters/mongo/client.go:91", "db tls setup from sslmode": "apps/kira-space/internal/adapters/mongo/client.go:79", "error to ipc code mapping": "apps/kira-space/internal/adapters/mongo/errors.go:14", "db read paging with cursor token": "apps/kira-space/internal/adapters/mongo/read.go:80"}}
{"module": "apps/kira-space/internal/adapters/mysql", "features": [{"phrase": "db connection config build (uri or fields)", "role": "calls"}], "evidence": {}}
{"module": "apps/kira-space/internal/adapters/mysqlfamily", "features": [{"phrase": "db connection config build (uri or fields)", "role": "owns"}, {"phrase": "db tls setup from sslmode", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "owns"}, {"phrase": "db column type class mapping", "role": "owns"}], "evidence": {"db connection config build (uri or fields)": "apps/kira-space/internal/adapters/mysqlfamily/client.go:162", "db tls setup from sslmode": "apps/kira-space/internal/adapters/mysqlfamily/client.go:131", "error to ipc code mapping": "apps/kira-space/internal/adapters/mysqlfamily/errors.go:14", "db column type class mapping": "apps/kira-space/internal/adapters/mysqlfamily/read.go:41"}}
{"module": "apps/kira-space/internal/adapters/postgres", "features": [{"phrase": "db connection config build (uri or fields)", "role": "owns"}, {"phrase": "db tls setup from sslmode", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "owns"}, {"phrase": "db column type class mapping", "role": "owns"}], "evidence": {"db connection config build (uri or fields)": "apps/kira-space/internal/adapters/postgres/client.go:29", "db tls setup from sslmode": "apps/kira-space/internal/adapters/postgres/client.go:147", "error to ipc code mapping": "apps/kira-space/internal/adapters/postgres/errors.go:14", "db column type class mapping": "apps/kira-space/internal/adapters/postgres/read.go:23"}}
{"module": "apps/kira-space/internal/adapters/redis", "features": [{"phrase": "db connection config build (uri or fields)", "role": "owns"}, {"phrase": "db tls setup from sslmode", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "owns"}, {"phrase": "db read paging with cursor token", "role": "owns"}], "evidence": {"db connection config build (uri or fields)": "apps/kira-space/internal/adapters/redis/client.go:36", "db tls setup from sslmode": "apps/kira-space/internal/adapters/redis/client.go:82", "error to ipc code mapping": "apps/kira-space/internal/adapters/redis/errors.go:17", "db read paging with cursor token": "apps/kira-space/internal/adapters/redis/read.go:74"}}
{"module": "apps/kira-space/internal/adapters/relational", "features": [{"phrase": "db connection lifecycle (connect, disconnect, test)", "role": "owns"}], "evidence": {"db connection lifecycle (connect, disconnect, test)": "apps/kira-space/internal/adapters/relational/connstate.go:22"}}
{"module": "apps/kira-space/internal/adapters/s3", "features": [{"phrase": "db read paging with cursor token", "role": "owns"}, {"phrase": "number date size formatting", "role": "owns"}, {"phrase": "db connection config build (uri or fields)", "role": "calls"}, {"phrase": "error to ipc code mapping", "role": "calls"}], "evidence": {"db read paging with cursor token": "apps/kira-space/internal/adapters/s3/catalog.go:58", "number date size formatting": "apps/kira-space/internal/adapters/s3/read.go:21"}}
{"module": "apps/kira-space/internal/adapters/sqlite", "features": [{"phrase": "db connection config build (uri or fields)", "role": "owns"}, {"phrase": "db column type class mapping", "role": "owns"}, {"phrase": "error to ipc code mapping", "role": "owns"}, {"phrase": "sql identifier quoting", "role": "calls"}], "evidence": {"db connection config build (uri or fields)": "apps/kira-space/internal/adapters/sqlite/client.go:70", "db column type class mapping": "apps/kira-space/internal/adapters/sqlite/read.go:27", "error to ipc code mapping": "apps/kira-space/internal/adapters/sqlite/errors.go:25"}}
{"module": "apps/kira-space/internal/adapters/sqs", "features": [{"phrase": "db connection config build (uri or fields)", "role": "calls"}, {"phrase": "error to ipc code mapping", "role": "calls"}], "evidence": {}}
```

Vocab after I4 (`p825/vocab.txt`):

```
agent sandbox tool denials
byte-budget lru cache
clipboard copy and read
coalesce in-flight calls
config file edit (read-modify-save with conflict retry)
config folder store (list read save hash watch)
debounce and throttle
dialog and modal surface
dom event listener
error to ipc code mapping
in-process event bus
file watching
git diff and patch
id generation
in-memory ts cache
list virtualization
local storage sync
loopback mcp http server
monaco edit keys and undoable replace
number date size formatting
path match and glob
polling timer
go string quote and escape
retry with backoff
run git command
spawn a process
studio view runtime (connection gate, runtime and page stores)
supervised process run (own session, timeout, graceful cancel)
yaml edit keeping comments
tree model
markdown render
sql query build
studio view shell
config validation
file to db projection
delete or patch record
save record
desktop app startup
single-instance lock
composition root wiring
process tree memory measure
db op scheduler (run, cancel, list running ops)
per-connection rate throttle
live adapter connect and teardown
cached db page read
agent task board
workflow run engine
agent session tracker
task branch rebase run
workflow step library
journaled multi-file write with rollback
agent api request send under policy
api variable substitution
http host allow rule
desktop notification routing
agent usage limit tracking
postman import
gated secret reveal
secret value masking in output
app menu template
native file dialog
window tab persistence and move
git window connection registry
cli locate and version probe
ttl result cache
code search over repo files
file write with base-hash conflict
repo import
app home paths and layout
shared config pull from git
three-way config merge
db connection lifecycle (connect, disconnect, test)
datagrip connection import
macos keychain password read
mcp tool call audit log
db mcp tool server
agent approval broker
statement permission gate
external editor launch
db page and count cache with generations
agent shell command parse (no eval)
command effect classification
exec rule policy (allow, ask, deny)
default file handler registration
file type extension registry
generated block splice into file
git credential prompt broker
private unix socket listener
git error classification
git repo change watch
persistent git cat-file session
paged git log walk
git output parse and argv build
git credential prompt relay
code host provider registry
code host provider via cli
code host link parse
supervised process run
git write op argv build
git progress parse
git in-progress operation detect
git path unicode normalize
git op preflight classification
git status summary
user shell script run
branch review base resolution
review comment store
line range projection across diff
git ipc method table
git repo session registry
git commit search
git auto fetch
change request sync
git op run with preflight
columnar commit store and chunk pack
credit-gated chunk stream
grpc call client
grpc schema resolve and cache
outbound http request send
native image clipboard write
kept variable store with ttl expiry
trusted lan network detect
os owner authentication prompt
pii column masking
unmasked column review
mask rule store
config folder store
mcp bearer token mint and verify
phone terminal websocket bridge
terminal output replay ring
mobile web server on lan
mobile device pairing
mobile event stream hub
external file open to tabs
operation log
git spawn recording
columnar page codec and builders
postman export
pre-connect process supervisor
validation proof session review
image format check
explain plan normalize
repo settings store
restart session restore offers
sqlite db open and migrate
mcp table allow list
task file submit pipeline
unified text diff
content-addressed blob store
task folder file store
db tree metadata cache
tracked item update diff
agent settings file store
agent launch settings prepare
agent settings render per provider
agent context file store
agent run mcp tool server
agent config import and export
agent config backup and restore
agent sandbox profile (seatbelt policy)
sandbox denial tracking
loopback connect proxy with host allowlist
window event emit (signal, broadcast)
event batch coalescing
app settings sections (validate, read, upsert)
settings leaf table store
window record store
app update check and install
release step planning (install stepping)
config secret and env reference resolve
credential shape detect
os desktop notification post
docker engine endpoint resolve (context, tls)
container log, stats and exec streams
container restore after engine restart
container edit and recreate
embedded server lifecycle
exclusive advisory file lock
file read and write seam (policy, atomic write)
go event debounce
git remote url normalize
agent provider registry
agent hook event queue
agent cli headless run
user mcp server list via agent cli
agent hook event server
mcp server install via agent cli
keep awake power assertion
iso time format and parse
byte stream line split
llm prompt registry and override store
prompt template render
prompt copy and style check
prompt size budget report
daily rolling log file
login shell argv build
login shell env probe
ordered pending queue
pending approval broker (fifo, timeout, approve/deny)
color palette names and validation
process root tracking
run outcome classification
script run lifecycle (start, stop, resume)
script schedule (cron fire)
run log store
script store and validation
secret encryption with keychain key
secret row store
app quit confirmation with flush
window open and bounds restore
sort order reindex
startup failure alert
pty terminal session
terminal move between windows (hold, adopt)
terminal escape strip and tail
rewrite protected token loss check
bounded local tool run
ndjson stdio worker process
db tls setup from sslmode
db connection config build (uri or fields)
sql identifier quoting
db column type class mapping
db read paging with cursor token
db connection set (per-database lru, single-flight dial)
```

## Unit I5

Audit: `{"unit":"I5","agent":"ad6f9199e190cae7d","fresh":143046,"total":2542054,"steps":21,"model":"claude-opus-5-5","seconds":141,"codegraph":5,"forbidden":[],"cards":40,"lines":40,"missing":[],"extra":[],"dup":[],"families":0}`

Output (`p825/units/I5.jsonl`):

```jsonl
{"module": "apps/kira-space/frontend/src/studio", "features": [{"phrase": "json and xml beautify (lossless)", "role": "owns"}, {"phrase": "studio module boot (sync init, hydrate)", "role": "owns"}, {"phrase": "renderer debug hooks install", "role": "owns"}], "evidence": {"json and xml beautify (lossless)": "apps/kira-space/frontend/src/studio/beautify.ts:92", "studio module boot (sync init, hydrate)": "apps/kira-space/frontend/src/studio/boot.ts:17", "renderer debug hooks install": "apps/kira-space/frontend/src/studio/debugHooks.ts:172"}}
{"module": "apps/kira-space/frontend/src/studio/api", "features": [{"phrase": "api collections tree view (select, drag, menu)", "role": "owns"}, {"phrase": "api variables matrix editor", "role": "owns"}, {"phrase": "tree model", "role": "calls"}, {"phrase": "list virtualization", "role": "calls"}], "evidence": {"api collections tree view (select, drag, menu)": "apps/kira-space/frontend/src/studio/api/CollectionsTree.vue:47", "api variables matrix editor": "apps/kira-space/frontend/src/studio/api/VariablesMatrix.vue:1"}}
{"module": "apps/kira-space/frontend/src/studio/api/state", "features": [{"phrase": "push-invalidated query sync (bridge event to query refresh)", "role": "owns"}, {"phrase": "tree model", "role": "owns"}, {"phrase": "config file form queries (file, save, form, delete)", "role": "owns"}, {"phrase": "request history store (view, delete, clear)", "role": "owns"}], "evidence": {"push-invalidated query sync (bridge event to query refresh)": "apps/kira-space/frontend/src/studio/api/state/apiQueries.ts:263", "tree model": "apps/kira-space/frontend/src/studio/api/state/collections.ts:94", "config file form queries (file, save, form, delete)": "apps/kira-space/frontend/src/studio/api/state/apiFileQueries.ts:12", "request history store (view, delete, clear)": "apps/kira-space/frontend/src/studio/api/state/history.ts:37"}}
{"module": "apps/kira-space/frontend/src/studio/approvals", "features": [{"phrase": "approval review surface (per-kind renderers)", "role": "owns"}, {"phrase": "exec command token display", "role": "owns"}, {"phrase": "agent approval broker", "role": "calls"}], "evidence": {"approval review surface (per-kind renderers)": "apps/kira-space/frontend/src/studio/approvals/kinds.ts:410", "exec command token display": "apps/kira-space/frontend/src/studio/approvals/execTokens.ts:23"}}
{"module": "apps/kira-space/frontend/src/studio/bridge", "features": [{"phrase": "ipc bridge client (control, data, port events)", "role": "owns"}, {"phrase": "composition root wiring", "role": "owns"}], "evidence": {"ipc bridge client (control, data, port events)": "apps/kira-space/frontend/src/studio/bridge/index.ts:511", "composition root wiring": "apps/kira-space/frontend/src/studio/bridge/index.ts:511"}}
{"module": "apps/kira-space/frontend/src/studio/components", "features": [{"phrase": "request status badge display", "role": "owns"}], "evidence": {"request status badge display": "apps/kira-space/frontend/src/studio/components/HttpStatusBadge.vue:1"}}
{"module": "apps/kira-space/frontend/src/studio/docker", "features": [{"phrase": "docker ui context binding", "role": "owns"}], "evidence": {"docker ui context binding": "apps/kira-space/frontend/src/studio/docker/context.ts:9"}}
{"module": "apps/kira-space/frontend/src/studio/editor", "features": [{"phrase": "monaco editor host (completion, hover, diagnostics)", "role": "owns"}, {"phrase": "text find (pattern compile, match ranges)", "role": "owns"}, {"phrase": "large text chunked load", "role": "owns"}, {"phrase": "monaco edit keys and undoable replace", "role": "calls"}], "evidence": {"monaco editor host (completion, hover, diagnostics)": "apps/kira-space/frontend/src/studio/editor/MonacoHost.vue:1", "text find (pattern compile, match ranges)": "apps/kira-space/frontend/src/studio/editor/findRanges.ts:83", "large text chunked load": "apps/kira-space/frontend/src/studio/editor/chunkedText.ts:43"}}
{"module": "apps/kira-space/frontend/src/studio/kept", "features": [{"phrase": "kept variable display (highlight, hover, expiry countdown)", "role": "owns"}, {"phrase": "reveal confirm and re-ask flow", "role": "owns"}, {"phrase": "kept variable store with ttl expiry", "role": "calls"}], "evidence": {"kept variable display (highlight, hover, expiry countdown)": "apps/kira-space/frontend/src/studio/kept/keptHighlight.ts:25", "reveal confirm and re-ask flow": "apps/kira-space/frontend/src/studio/kept/useKeptReveal.ts:14"}}
{"module": "apps/kira-space/frontend/src/studio/project", "features": [{"phrase": "db object tree filter and grouping", "role": "owns"}, {"phrase": "connection drag reorder", "role": "owns"}, {"phrase": "tree model", "role": "calls"}, {"phrase": "datagrip connection import", "role": "calls"}], "evidence": {"db object tree filter and grouping": "apps/kira-space/frontend/src/studio/project/filterTree.ts:50", "connection drag reorder": "apps/kira-space/frontend/src/studio/project/connectionReorder.ts:16"}}
{"module": "apps/kira-space/frontend/src/studio/project/connection", "features": [{"phrase": "connection editor form", "role": "owns"}, {"phrase": "mask rule editor", "role": "owns"}, {"phrase": "mcp table allow list", "role": "calls"}, {"phrase": "unmasked column review", "role": "calls"}], "evidence": {"connection editor form": "apps/kira-space/frontend/src/studio/project/connection/form.ts:5", "mask rule editor": "apps/kira-space/frontend/src/studio/project/connection/MaskRuleList.vue:1"}}
{"module": "apps/kira-space/frontend/src/studio/project/credentialPaste", "features": [{"phrase": "credential paste parse", "role": "owns"}], "evidence": {"credential paste parse": "apps/kira-space/frontend/src/studio/project/credentialPaste/parse.ts:587"}}
{"module": "apps/kira-space/frontend/src/studio/project/state", "features": [{"phrase": "tree model", "role": "owns"}, {"phrase": "reveal confirm and re-ask flow", "role": "owns"}], "evidence": {"tree model": "apps/kira-space/frontend/src/studio/project/state/tree.ts:96", "reveal confirm and re-ask flow": "apps/kira-space/frontend/src/studio/project/state/connectionReveal.ts:11"}}
{"module": "apps/kira-space/frontend/src/studio/proof", "features": [{"phrase": "mermaid diagram render", "role": "owns"}, {"phrase": "element screenshot capture and save", "role": "owns"}, {"phrase": "markdown render", "role": "owns"}, {"phrase": "validation proof session review", "role": "calls"}], "evidence": {"mermaid diagram render": "apps/kira-space/frontend/src/studio/proof/diagramRender.ts:116", "element screenshot capture and save": "apps/kira-space/frontend/src/studio/proof/useProofScreenshot.ts:52", "markdown render": "apps/kira-space/frontend/src/studio/proof/markdownRender.ts:24"}}
{"module": "apps/kira-space/frontend/src/studio/shortcuts", "features": [{"phrase": "command palette commands", "role": "owns"}], "evidence": {"command palette commands": "apps/kira-space/frontend/src/studio/shortcuts/studioCommands.ts:9"}}
{"module": "apps/kira-space/frontend/src/studio/state", "features": [{"phrase": "connection state store (renderer)", "role": "owns"}, {"phrase": "push-invalidated query sync (bridge event to query refresh)", "role": "owns"}, {"phrase": "config file form queries (file, save, form, delete)", "role": "owns"}, {"phrase": "conflict overwrite confirm and resend", "role": "owns"}], "evidence": {"connection state store (renderer)": "apps/kira-space/frontend/src/studio/state/connections.ts:15", "push-invalidated query sync (bridge event to query refresh)": "apps/kira-space/frontend/src/studio/state/connectionConfig.ts:102", "config file form queries (file, save, form, delete)": "apps/kira-space/frontend/src/studio/state/connectionConfig.ts:29", "conflict overwrite confirm and resend": "apps/kira-space/frontend/src/studio/state/guardedSavedWrite.ts:6"}}
{"module": "apps/kira-space/frontend/src/studio/theme", "features": [{"phrase": "column type icon and color", "role": "owns"}], "evidence": {"column type icon and color": "apps/kira-space/frontend/src/studio/theme/icons.ts:121"}}
{"module": "apps/kira-space/frontend/src/studio/views/browse", "features": [{"phrase": "studio view shell", "role": "owns"}, {"phrase": "studio view runtime (connection gate, runtime and page stores)", "role": "calls"}], "evidence": {"studio view shell": "apps/kira-space/frontend/src/studio/views/browse/state.ts:68"}}
{"module": "apps/kira-space/frontend/src/studio/views/console", "features": [{"phrase": "sql console run (statement split, run, explain)", "role": "owns"}, {"phrase": "sql completion and diagnostics", "role": "owns"}, {"phrase": "console text format", "role": "owns"}, {"phrase": "console transaction tracking", "role": "owns"}], "evidence": {"sql console run (statement split, run, explain)": "apps/kira-space/frontend/src/studio/views/console/useConsoleRun.ts:18", "sql completion and diagnostics": "apps/kira-space/frontend/src/studio/views/console/sqlLanguageService.ts:39", "console text format": "apps/kira-space/frontend/src/studio/views/console/format.ts:200", "console transaction tracking": "apps/kira-space/frontend/src/studio/views/console/transaction.ts:181"}}
{"module": "apps/kira-space/frontend/src/studio/views/definition", "features": [{"phrase": "studio view shell", "role": "owns"}, {"phrase": "table definition view (columns, indexes, constraints)", "role": "owns"}, {"phrase": "studio view runtime (connection gate, runtime and page stores)", "role": "calls"}], "evidence": {"studio view shell": "apps/kira-space/frontend/src/studio/views/definition/state.ts:36", "table definition view (columns, indexes, constraints)": "apps/kira-space/frontend/src/studio/views/definition/DefinitionView.vue:1"}}
{"module": "apps/kira-space/frontend/src/studio/views/documents", "features": [{"phrase": "studio view shell", "role": "owns"}, {"phrase": "document edit (editor, save, insert, delete)", "role": "owns"}, {"phrase": "immediate row mutation (insert, update, delete)", "role": "calls"}, {"phrase": "studio view runtime (connection gate, runtime and page stores)", "role": "calls"}], "evidence": {"studio view shell": "apps/kira-space/frontend/src/studio/views/documents/state.ts:45", "document edit (editor, save, insert, delete)": "apps/kira-space/frontend/src/studio/views/documents/useDocumentEdit.ts:13"}}
{"module": "apps/kira-space/frontend/src/studio/views/grid", "features": [{"phrase": "studio view shell", "role": "owns"}, {"phrase": "staged cell edits (pending changes, reconcile)", "role": "owns"}, {"phrase": "foreign key row preview", "role": "owns"}, {"phrase": "grid paste into cells", "role": "owns"}], "evidence": {"studio view shell": "apps/kira-space/frontend/src/studio/views/grid/state.ts:69", "staged cell edits (pending changes, reconcile)": "apps/kira-space/frontend/src/studio/views/grid/pendingChanges.ts:92", "foreign key row preview": "apps/kira-space/frontend/src/studio/views/grid/fkPreview.ts:44", "grid paste into cells": "apps/kira-space/frontend/src/studio/views/grid/paste.ts:17"}}
{"module": "apps/kira-space/frontend/src/studio/views/grid/slick", "features": [{"phrase": "slickgrid cell display and editor", "role": "owns"}], "evidence": {"slickgrid cell display and editor": "apps/kira-space/frontend/src/studio/views/grid/slick/dataSource.ts:21"}}
{"module": "apps/kira-space/frontend/src/studio/views/grpcrequest", "features": [{"phrase": "grpc request view", "role": "owns"}, {"phrase": "grpc schema resolve and cache", "role": "owns"}, {"phrase": "request history store (view, delete, clear)", "role": "calls"}, {"phrase": "api variable substitution", "role": "calls"}], "evidence": {"grpc request view": "apps/kira-space/frontend/src/studio/views/grpcrequest/state.ts:121", "grpc schema resolve and cache": "apps/kira-space/frontend/src/studio/views/grpcrequest/schemaQuery.ts:142"}}
{"module": "apps/kira-space/frontend/src/studio/views/httprequest", "features": [{"phrase": "http request view", "role": "owns"}, {"phrase": "outbound http request send", "role": "calls"}, {"phrase": "request history store (view, delete, clear)", "role": "calls"}, {"phrase": "text find (pattern compile, match ranges)", "role": "calls"}], "evidence": {"http request view": "apps/kira-space/frontend/src/studio/views/httprequest/state.ts:122"}}
{"module": "apps/kira-space/frontend/src/studio/views/keyvalue", "features": [{"phrase": "key-value pane", "role": "calls"}], "evidence": {}}
{"module": "apps/kira-space/frontend/src/studio/views/shared", "features": [{"phrase": "studio view runtime (connection gate, runtime and page stores)", "role": "owns"}, {"phrase": "clipboard row formats (tsv, csv, json, insert)", "role": "owns"}, {"phrase": "edit buffer (dirty, beautify, revert)", "role": "owns"}, {"phrase": "immediate row mutation (insert, update, delete)", "role": "owns"}], "evidence": {"studio view runtime (connection gate, runtime and page stores)": "apps/kira-space/frontend/src/studio/views/shared/useConnectionGate.ts:22", "clipboard row formats (tsv, csv, json, insert)": "apps/kira-space/frontend/src/studio/views/shared/clipboardFormats.ts:28", "edit buffer (dirty, beautify, revert)": "apps/kira-space/frontend/src/studio/views/shared/useEditBuffer.ts:36", "immediate row mutation (insert, update, delete)": "apps/kira-space/frontend/src/studio/views/shared/immediateMutation.ts:10"}}
{"module": "apps/kira-space/frontend/src/studio/views/shared/celleditor", "features": [{"phrase": "cell value format detect", "role": "owns"}, {"phrase": "cell value codec (hex, base64, timestamp)", "role": "owns"}, {"phrase": "cell value generate", "role": "owns"}, {"phrase": "edit buffer (dirty, beautify, revert)", "role": "calls"}], "evidence": {"cell value format detect": "apps/kira-space/frontend/src/studio/views/shared/celleditor/detect.ts:336", "cell value codec (hex, base64, timestamp)": "apps/kira-space/frontend/src/studio/views/shared/celleditor/binary.ts:8", "cell value generate": "apps/kira-space/frontend/src/studio/views/shared/celleditor/generate.ts:49"}}
{"module": "apps/kira-space/frontend/src/studio/views/shared/document", "features": [{"phrase": "ejson document parse", "role": "owns"}, {"phrase": "document page stats worker job", "role": "owns"}, {"phrase": "document tree render", "role": "owns"}], "evidence": {"ejson document parse": "apps/kira-space/frontend/src/studio/views/shared/document/ejson.ts:316", "document page stats worker job": "apps/kira-space/frontend/src/studio/views/shared/document/pageStatsStore.ts:21", "document tree render": "apps/kira-space/frontend/src/studio/views/shared/document/DocumentTree.vue:1"}}
{"module": "apps/kira-space/frontend/src/studio/views/shared/fields", "features": [{"phrase": "editable name-value rows table", "role": "owns"}], "evidence": {"editable name-value rows table": "apps/kira-space/frontend/src/studio/views/shared/fields/FieldRowsTable.vue:1"}}
{"module": "apps/kira-space/frontend/src/studio/views/shared/keyvalue", "features": [{"phrase": "key-value pane", "role": "owns"}, {"phrase": "conflict overwrite confirm and resend", "role": "owns"}, {"phrase": "immediate row mutation (insert, update, delete)", "role": "calls"}], "evidence": {"key-value pane": "apps/kira-space/frontend/src/studio/views/shared/keyvalue/state.ts:39", "conflict overwrite confirm and resend": "apps/kira-space/frontend/src/studio/views/shared/keyvalue/mutations.ts:29"}}
{"module": "apps/kira-space/frontend/src/studio/views/shared/page", "features": [{"phrase": "paged view store (page, search, navigation)", "role": "owns"}, {"phrase": "in-page search with match index", "role": "owns"}, {"phrase": "column width measure", "role": "owns"}, {"phrase": "paged load run", "role": "owns"}], "evidence": {"paged view store (page, search, navigation)": "apps/kira-space/frontend/src/studio/views/shared/page/store.ts:74", "in-page search with match index": "apps/kira-space/frontend/src/studio/views/shared/page/search.ts:76", "column width measure": "apps/kira-space/frontend/src/studio/views/shared/page/columns.ts:57", "paged load run": "apps/kira-space/frontend/src/studio/views/shared/page/load.ts:14"}}
{"module": "apps/kira-space/frontend/src/studio/views/shared/request", "features": [{"phrase": "request op lifecycle (begin, stop, fail)", "role": "owns"}, {"phrase": "request tab save", "role": "owns"}, {"phrase": "api variable substitution", "role": "calls"}], "evidence": {"request op lifecycle (begin, stop, fail)": "apps/kira-space/frontend/src/studio/views/shared/request/requestOp.ts:27", "request tab save": "apps/kira-space/frontend/src/studio/views/shared/request/useRequestTabSave.ts:25"}}
{"module": "apps/kira-space/frontend/src/studio/views/shared/slick", "features": [{"phrase": "slickgrid data source and selection", "role": "owns"}, {"phrase": "grid selection copy", "role": "owns"}], "evidence": {"slickgrid data source and selection": "apps/kira-space/frontend/src/studio/views/shared/slick/dataSource.ts:137", "grid selection copy": "apps/kira-space/frontend/src/studio/views/shared/slick/selectionCopy.ts:85"}}
{"module": "apps/kira-space/frontend/src/studio/views/stream", "features": [{"phrase": "studio view shell", "role": "owns"}, {"phrase": "stream message produce and delete", "role": "owns"}, {"phrase": "filter history menu", "role": "owns"}, {"phrase": "immediate row mutation (insert, update, delete)", "role": "calls"}], "evidence": {"studio view shell": "apps/kira-space/frontend/src/studio/views/stream/state.ts:102", "stream message produce and delete": "apps/kira-space/frontend/src/studio/views/stream/mutations.ts:15", "filter history menu": "apps/kira-space/frontend/src/studio/views/stream/streamFilterHistory.ts:27"}}
{"module": "apps/kira-space/frontend/src/studio/workbench", "features": [{"phrase": "object upload dialog", "role": "owns"}], "evidence": {"object upload dialog": "apps/kira-space/frontend/src/studio/workbench/UploadObjectDialog.vue:1"}}
{"module": "apps/kira-space/frontend/src/studio/workbench/exec", "features": [{"phrase": "exec rule editor", "role": "owns"}, {"phrase": "exec rule policy (allow, ask, deny)", "role": "calls"}], "evidence": {"exec rule editor": "apps/kira-space/frontend/src/studio/workbench/exec/execRules.ts:34"}}
{"module": "apps/kira-space/frontend/src/studio/workbench/panels", "features": [{"phrase": "studio start page", "role": "owns"}], "evidence": {"studio start page": "apps/kira-space/frontend/src/studio/workbench/panels/StudioStart.vue:1"}}
{"module": "apps/kira-space/frontend/src/studio/workbench/settings", "features": [{"phrase": "studio mcp settings panes", "role": "owns"}, {"phrase": "app settings sections (validate, read, upsert)", "role": "calls"}], "evidence": {"studio mcp settings panes": "apps/kira-space/frontend/src/studio/workbench/settings/StudioMcpServerPane.vue:1"}}
{"module": "apps/kira-space/frontend/src/studio/workers/parse", "features": [{"phrase": "parse worker job queue (inline fallback, abort)", "role": "owns"}], "evidence": {"parse worker job queue (inline fallback, abort)": "apps/kira-space/frontend/src/studio/workers/parse/client.ts:43"}}
```

Vocab after I5 (`p825/vocab.txt`):

```
agent sandbox tool denials
byte-budget lru cache
clipboard copy and read
coalesce in-flight calls
config file edit (read-modify-save with conflict retry)
config folder store (list read save hash watch)
debounce and throttle
dialog and modal surface
dom event listener
error to ipc code mapping
in-process event bus
file watching
git diff and patch
id generation
in-memory ts cache
list virtualization
local storage sync
loopback mcp http server
monaco edit keys and undoable replace
number date size formatting
path match and glob
polling timer
go string quote and escape
retry with backoff
run git command
spawn a process
studio view runtime (connection gate, runtime and page stores)
supervised process run (own session, timeout, graceful cancel)
yaml edit keeping comments
tree model
markdown render
sql query build
studio view shell
config validation
file to db projection
delete or patch record
save record
desktop app startup
single-instance lock
composition root wiring
process tree memory measure
db op scheduler (run, cancel, list running ops)
per-connection rate throttle
live adapter connect and teardown
cached db page read
agent task board
workflow run engine
agent session tracker
task branch rebase run
workflow step library
journaled multi-file write with rollback
agent api request send under policy
api variable substitution
http host allow rule
desktop notification routing
agent usage limit tracking
postman import
gated secret reveal
secret value masking in output
app menu template
native file dialog
window tab persistence and move
git window connection registry
cli locate and version probe
ttl result cache
code search over repo files
file write with base-hash conflict
repo import
app home paths and layout
shared config pull from git
three-way config merge
db connection lifecycle (connect, disconnect, test)
datagrip connection import
macos keychain password read
mcp tool call audit log
db mcp tool server
agent approval broker
statement permission gate
external editor launch
db page and count cache with generations
agent shell command parse (no eval)
command effect classification
exec rule policy (allow, ask, deny)
default file handler registration
file type extension registry
generated block splice into file
git credential prompt broker
private unix socket listener
git error classification
git repo change watch
persistent git cat-file session
paged git log walk
git output parse and argv build
git credential prompt relay
code host provider registry
code host provider via cli
code host link parse
supervised process run
git write op argv build
git progress parse
git in-progress operation detect
git path unicode normalize
git op preflight classification
git status summary
user shell script run
branch review base resolution
review comment store
line range projection across diff
git ipc method table
git repo session registry
git commit search
git auto fetch
change request sync
git op run with preflight
columnar commit store and chunk pack
credit-gated chunk stream
grpc call client
grpc schema resolve and cache
outbound http request send
native image clipboard write
kept variable store with ttl expiry
trusted lan network detect
os owner authentication prompt
pii column masking
unmasked column review
mask rule store
config folder store
mcp bearer token mint and verify
phone terminal websocket bridge
terminal output replay ring
mobile web server on lan
mobile device pairing
mobile event stream hub
external file open to tabs
operation log
git spawn recording
columnar page codec and builders
postman export
pre-connect process supervisor
validation proof session review
image format check
explain plan normalize
repo settings store
restart session restore offers
sqlite db open and migrate
mcp table allow list
task file submit pipeline
unified text diff
content-addressed blob store
task folder file store
db tree metadata cache
tracked item update diff
agent settings file store
agent launch settings prepare
agent settings render per provider
agent context file store
agent run mcp tool server
agent config import and export
agent config backup and restore
agent sandbox profile (seatbelt policy)
sandbox denial tracking
loopback connect proxy with host allowlist
window event emit (signal, broadcast)
event batch coalescing
app settings sections (validate, read, upsert)
settings leaf table store
window record store
app update check and install
release step planning (install stepping)
config secret and env reference resolve
credential shape detect
os desktop notification post
docker engine endpoint resolve (context, tls)
container log, stats and exec streams
container restore after engine restart
container edit and recreate
embedded server lifecycle
exclusive advisory file lock
file read and write seam (policy, atomic write)
go event debounce
git remote url normalize
agent provider registry
agent hook event queue
agent cli headless run
user mcp server list via agent cli
agent hook event server
mcp server install via agent cli
keep awake power assertion
iso time format and parse
byte stream line split
llm prompt registry and override store
prompt template render
prompt copy and style check
prompt size budget report
daily rolling log file
login shell argv build
login shell env probe
ordered pending queue
pending approval broker (fifo, timeout, approve/deny)
color palette names and validation
process root tracking
run outcome classification
script run lifecycle (start, stop, resume)
script schedule (cron fire)
run log store
script store and validation
secret encryption with keychain key
secret row store
app quit confirmation with flush
window open and bounds restore
sort order reindex
startup failure alert
pty terminal session
terminal move between windows (hold, adopt)
terminal escape strip and tail
rewrite protected token loss check
bounded local tool run
ndjson stdio worker process
db tls setup from sslmode
db connection config build (uri or fields)
sql identifier quoting
db column type class mapping
db read paging with cursor token
db connection set (per-database lru, single-flight dial)
json and xml beautify (lossless)
studio module boot (sync init, hydrate)
renderer debug hooks install
api collections tree view (select, drag, menu)
api variables matrix editor
push-invalidated query sync (bridge event to query refresh)
config file form queries (file, save, form, delete)
request history store (view, delete, clear)
approval review surface (per-kind renderers)
exec command token display
ipc bridge client (control, data, port events)
request status badge display
docker ui context binding
monaco editor host (completion, hover, diagnostics)
text find (pattern compile, match ranges)
large text chunked load
kept variable display (highlight, hover, expiry countdown)
reveal confirm and re-ask flow
db object tree filter and grouping
connection drag reorder
connection editor form
mask rule editor
credential paste parse
mermaid diagram render
element screenshot capture and save
command palette commands
connection state store (renderer)
conflict overwrite confirm and resend
column type icon and color
sql console run (statement split, run, explain)
sql completion and diagnostics
console text format
console transaction tracking
table definition view (columns, indexes, constraints)
document edit (editor, save, insert, delete)
immediate row mutation (insert, update, delete)
staged cell edits (pending changes, reconcile)
foreign key row preview
grid paste into cells
slickgrid cell display and editor
grpc request view
http request view
key-value pane
clipboard row formats (tsv, csv, json, insert)
edit buffer (dirty, beautify, revert)
cell value format detect
cell value codec (hex, base64, timestamp)
cell value generate
ejson document parse
document page stats worker job
document tree render
editable name-value rows table
paged view store (page, search, navigation)
in-page search with match index
column width measure
paged load run
request op lifecycle (begin, stop, fail)
request tab save
slickgrid data source and selection
grid selection copy
stream message produce and delete
filter history menu
object upload dialog
exec rule editor
studio start page
studio mcp settings panes
parse worker job queue (inline fallback, abort)
```

## Unit I6

Audit: `{"unit":"I6","agent":"add8421b0ddd6f7a6","fresh":172643,"total":2896422,"steps":22,"model":"claude-opus-5-5","seconds":175,"codegraph":6,"forbidden":[],"cards":55,"lines":55,"missing":[],"extra":[],"dup":[],"families":0}`

Output (`p825/units/I6.jsonl`):

```jsonl
{"module": "apps/kira-space/frontend/mobile", "features": [{"phrase": "mobile app shell and routing", "role": "owns"}, {"phrase": "mobile sse stream with reconnect", "role": "calls"}, {"phrase": "mobile pairing auth state", "role": "calls"}], "evidence": {"mobile app shell and routing": "apps/kira-space/frontend/mobile/router.ts:11"}}
{"module": "apps/kira-space/frontend/mobile/api", "features": [{"phrase": "mobile http client (json, idempotency key, 401 handler)", "role": "owns"}, {"phrase": "mobile sse stream with reconnect", "role": "owns"}, {"phrase": "ade read-side push upkeep (single-flight refetch, run merge, log append)", "role": "calls"}, {"phrase": "id generation", "role": "calls"}], "evidence": {"mobile http client (json, idempotency key, 401 handler)": "apps/kira-space/frontend/mobile/api/http.ts:65", "mobile sse stream with reconnect": "apps/kira-space/frontend/mobile/api/events.ts:69"}}
{"module": "apps/kira-space/frontend/mobile/approvals", "features": [{"phrase": "approval kind definitions (zod payload)", "role": "owns"}, {"phrase": "approval review surface (per-kind renderers)", "role": "calls"}], "evidence": {"approval kind definitions (zod payload)": "apps/kira-space/frontend/mobile/approvals/kinds.ts:7"}}
{"module": "apps/kira-space/frontend/mobile/components", "features": [{"phrase": "agent session reply send", "role": "owns"}, {"phrase": "approval review surface (per-kind renderers)", "role": "calls"}, {"phrase": "dialog and modal surface", "role": "calls"}], "evidence": {"agent session reply send": "apps/kira-space/frontend/mobile/components/ReplySheet.vue:39"}}
{"module": "apps/kira-space/frontend/mobile/screens", "features": [{"phrase": "later shelf capture and reorder", "role": "owns"}, {"phrase": "ade plan view model (cards, groups, needs)", "role": "calls"}, {"phrase": "remote terminal websocket client (offset resume, reconnect)", "role": "calls"}, {"phrase": "debounce and throttle", "role": "calls"}], "evidence": {"later shelf capture and reorder": "apps/kira-space/frontend/mobile/screens/LaterShelf.vue:28"}}
{"module": "apps/kira-space/frontend/mobile/state", "features": [{"phrase": "ade plan view model (cards, groups, needs)", "role": "owns"}, {"phrase": "ade task write mutations", "role": "owns"}, {"phrase": "mobile pairing auth state", "role": "owns"}, {"phrase": "polling timer", "role": "calls"}], "evidence": {"ade plan view model (cards, groups, needs)": "apps/kira-space/frontend/mobile/state/useAgentsModel.ts:123", "ade task write mutations": "apps/kira-space/frontend/mobile/state/useAdeWrites.ts:16", "mobile pairing auth state": "apps/kira-space/frontend/mobile/state/auth.ts:31"}}
{"module": "apps/kira-space/frontend/mobile/terminal", "features": [{"phrase": "remote terminal websocket client (offset resume, reconnect)", "role": "owns"}, {"phrase": "debounce and throttle", "role": "calls"}], "evidence": {"remote terminal websocket client (offset resume, reconnect)": "apps/kira-space/frontend/mobile/terminal/useRemoteTerminal.ts:32"}}
{"module": "apps/kira-space/frontend/src", "features": [{"phrase": "desktop renderer boot and app shell", "role": "owns"}, {"phrase": "push-invalidated query sync (bridge event to query refresh)", "role": "calls"}, {"phrase": "command palette commands", "role": "calls"}, {"phrase": "window tab persistence and move", "role": "calls"}], "evidence": {"desktop renderer boot and app shell": "apps/kira-space/frontend/src/main.ts:67"}}
{"module": "apps/kira-space/frontend/src/ade", "features": [{"phrase": "push-invalidated query sync (bridge event to query refresh)", "role": "owns"}, {"phrase": "ade read-side push upkeep (single-flight refetch, run merge, log append)", "role": "calls"}, {"phrase": "debounce and throttle", "role": "calls"}], "evidence": {"push-invalidated query sync (bridge event to query refresh)": "apps/kira-space/frontend/src/ade/queries.ts:33"}}
{"module": "apps/kira-space/frontend/src/ade/v2", "features": [{"phrase": "ade read-side push upkeep (single-flight refetch, run merge, log append)", "role": "owns"}, {"phrase": "ade task server-state queries and mutations", "role": "owns"}, {"phrase": "confirm-run dialog action", "role": "owns"}, {"phrase": "polling timer", "role": "calls"}], "evidence": {"ade read-side push upkeep (single-flight refetch, run merge, log append)": "apps/kira-space/frontend/src/ade/v2/readSignals.ts:31", "ade task server-state queries and mutations": "apps/kira-space/frontend/src/ade/v2/queries.ts:138", "confirm-run dialog action": "apps/kira-space/frontend/src/ade/v2/useConfirmRun.ts:6"}}
{"module": "apps/kira-space/frontend/src/ade/v2/agents", "features": [{"phrase": "agent file editor (load, save, guard)", "role": "owns"}, {"phrase": "agent context file store", "role": "calls"}], "evidence": {"agent file editor (load, save, guard)": "apps/kira-space/frontend/src/ade/v2/agents/useAgentFileEditor.ts:18"}}
{"module": "apps/kira-space/frontend/src/ade/v2/artifacts", "features": [{"phrase": "task links and artifacts (add, edit, group)", "role": "calls"}], "evidence": {}}
{"module": "apps/kira-space/frontend/src/ade/v2/automation", "features": [{"phrase": "automation script run chips", "role": "owns"}, {"phrase": "script run lifecycle (start, stop, resume)", "role": "calls"}], "evidence": {"automation script run chips": "apps/kira-space/frontend/src/ade/v2/automation/useChipRuns.ts:7"}}
{"module": "apps/kira-space/frontend/src/ade/v2/board", "features": [{"phrase": "needs-you attention list", "role": "owns"}, {"phrase": "workflow graph model (layout, routes, steps)", "role": "owns"}, {"phrase": "branch graph and rebase actions", "role": "owns"}, {"phrase": "task progress walk", "role": "owns"}], "evidence": {"needs-you attention list": "apps/kira-space/frontend/src/ade/v2/board/needsYou.ts:349", "workflow graph model (layout, routes, steps)": "apps/kira-space/frontend/src/ade/v2/board/workflowLayout.ts:125", "branch graph and rebase actions": "apps/kira-space/frontend/src/ade/v2/board/branchGraph.ts:71", "task progress walk": "apps/kira-space/frontend/src/ade/v2/board/progress.ts:332"}}
{"module": "apps/kira-space/frontend/src/ade/v2/context", "features": [{"phrase": "agent context editor pane", "role": "owns"}, {"phrase": "agent file editor (load, save, guard)", "role": "calls"}, {"phrase": "agent context file store", "role": "calls"}], "evidence": {"agent context editor pane": "apps/kira-space/frontend/src/ade/v2/context/queries.ts:11"}}
{"module": "apps/kira-space/frontend/src/ade/v2/details", "features": [{"phrase": "task details timeline and chain", "role": "owns"}, {"phrase": "task disk change accept and discard", "role": "owns"}, {"phrase": "markdown render", "role": "calls"}, {"phrase": "dialog and modal surface", "role": "calls"}], "evidence": {"task details timeline and chain": "apps/kira-space/frontend/src/ade/v2/details/taskChain.ts:31", "task disk change accept and discard": "apps/kira-space/frontend/src/ade/v2/details/useDetailsDisk.ts:34"}}
{"module": "apps/kira-space/frontend/src/ade/v2/dialog", "features": [{"phrase": "agent prompt dialog flow (compose, deliver, launch)", "role": "owns"}, {"phrase": "agent turn completion watch", "role": "owns"}, {"phrase": "dialog and modal surface", "role": "calls"}], "evidence": {"agent prompt dialog flow (compose, deliver, launch)": "apps/kira-space/frontend/src/ade/v2/dialog/flow.ts:312", "agent turn completion watch": "apps/kira-space/frontend/src/ade/v2/dialog/turnWatch.ts:25"}}
{"module": "apps/kira-space/frontend/src/ade/v2/files", "features": [{"phrase": "task file tree and search", "role": "owns"}, {"phrase": "tree model", "role": "calls"}, {"phrase": "monaco editor host (completion, hover, diagnostics)", "role": "calls"}, {"phrase": "debounce and throttle", "role": "calls"}], "evidence": {"task file tree and search": "apps/kira-space/frontend/src/ade/v2/files/fileTreeModel.ts:16"}}
{"module": "apps/kira-space/frontend/src/ade/v2/files/state", "features": [{"phrase": "task file tree and search", "role": "owns"}], "evidence": {"task file tree and search": "apps/kira-space/frontend/src/ade/v2/files/state/fileSearch.ts:83"}}
{"module": "apps/kira-space/frontend/src/ade/v2/later", "features": [{"phrase": "later shelf capture and reorder", "role": "owns"}, {"phrase": "ade plan view model (cards, groups, needs)", "role": "calls"}], "evidence": {"later shelf capture and reorder": "apps/kira-space/frontend/src/ade/v2/later/AdeLaterPage.vue:22"}}
{"module": "apps/kira-space/frontend/src/ade/v2/links", "features": [{"phrase": "task links and artifacts (add, edit, group)", "role": "owns"}, {"phrase": "dom event listener", "role": "calls"}], "evidence": {"task links and artifacts (add, edit, group)": "apps/kira-space/frontend/src/ade/v2/links/useTaskLinks.ts:19"}}
{"module": "apps/kira-space/frontend/src/ade/v2/needs", "features": [{"phrase": "needs-you item actions", "role": "owns"}, {"phrase": "needs-you attention list", "role": "calls"}], "evidence": {"needs-you item actions": "apps/kira-space/frontend/src/ade/v2/needs/useNeedsAction.ts:18"}}
{"module": "apps/kira-space/frontend/src/ade/v2/notes", "features": [{"phrase": "rich-text notes editor (tiptap markdown)", "role": "owns"}, {"phrase": "debounce and throttle", "role": "calls"}, {"phrase": "dom event listener", "role": "calls"}], "evidence": {"rich-text notes editor (tiptap markdown)": "apps/kira-space/frontend/src/ade/v2/notes/notesExtensions.ts:10"}}
{"module": "apps/kira-space/frontend/src/ade/v2/panel", "features": [{"phrase": "task panel header actions", "role": "owns"}, {"phrase": "workflow step move", "role": "owns"}, {"phrase": "dialog and modal surface", "role": "calls"}, {"phrase": "git diff and patch", "role": "calls"}], "evidence": {"task panel header actions": "apps/kira-space/frontend/src/ade/v2/panel/headerActions.ts:36", "workflow step move": "apps/kira-space/frontend/src/ade/v2/panel/useStepMoves.ts:8"}}
{"module": "apps/kira-space/frontend/src/ade/v2/plan", "features": [{"phrase": "ade plan view model (cards, groups, needs)", "role": "owns"}, {"phrase": "plan drag reorder", "role": "owns"}, {"phrase": "ade task write mutations", "role": "owns"}, {"phrase": "polling timer", "role": "calls"}], "evidence": {"ade plan view model (cards, groups, needs)": "apps/kira-space/frontend/src/ade/v2/plan/usePlanModel.ts:509", "plan drag reorder": "apps/kira-space/frontend/src/ade/v2/plan/usePlanDrag.ts:55", "ade task write mutations": "apps/kira-space/frontend/src/ade/v2/plan/useTaskWrites.ts:49"}}
{"module": "apps/kira-space/frontend/src/ade/v2/port", "features": [{"phrase": "agent config port queries and dialogs", "role": "owns"}, {"phrase": "agent config import and export", "role": "calls"}, {"phrase": "agent config backup and restore", "role": "calls"}, {"phrase": "dialog and modal surface", "role": "calls"}], "evidence": {"agent config port queries and dialogs": "apps/kira-space/frontend/src/ade/v2/port/queries.ts:15"}}
{"module": "apps/kira-space/frontend/src/ade/v2/pr", "features": [{"phrase": "pull request status glyph", "role": "owns"}], "evidence": {"pull request status glyph": "apps/kira-space/frontend/src/ade/v2/pr/prGlyph.ts:166"}}
{"module": "apps/kira-space/frontend/src/ade/v2/repos", "features": [{"phrase": "repos page (list navigation, config pick)", "role": "owns"}, {"phrase": "repo folder list (add, watch, hide, remove)", "role": "calls"}], "evidence": {"repos page (list navigation, config pick)": "apps/kira-space/frontend/src/ade/v2/repos/AdeReposPage.vue:114"}}
{"module": "apps/kira-space/frontend/src/ade/v2/request", "features": [{"phrase": "approval kind definitions (zod payload)", "role": "owns"}, {"phrase": "approval review surface (per-kind renderers)", "role": "calls"}], "evidence": {"approval kind definitions (zod payload)": "apps/kira-space/frontend/src/ade/v2/request/kinds.ts:7"}}
{"module": "apps/kira-space/frontend/src/ade/v2/review", "features": [{"phrase": "code review window (files, comments, host sync)", "role": "owns"}, {"phrase": "review working-tree diff marking", "role": "owns"}, {"phrase": "git diff and patch", "role": "calls"}, {"phrase": "review comment store", "role": "calls"}], "evidence": {"code review window (files, comments, host sync)": "apps/kira-space/frontend/src/ade/v2/review/useChangeRequestReview.ts:38", "review working-tree diff marking": "apps/kira-space/frontend/src/ade/v2/review/useReviewWorking.ts:30"}}
{"module": "apps/kira-space/frontend/src/ade/v2/run", "features": [{"phrase": "task run action and preview", "role": "owns"}, {"phrase": "dialog and modal surface", "role": "calls"}], "evidence": {"task run action and preview": "apps/kira-space/frontend/src/ade/v2/run/useTaskAction.ts:17"}}
{"module": "apps/kira-space/frontend/src/ade/v2/services", "features": [{"phrase": "required services gate", "role": "owns"}, {"phrase": "dialog and modal surface", "role": "calls"}], "evidence": {"required services gate": "apps/kira-space/frontend/src/ade/v2/services/requiredServices.ts:26"}}
{"module": "apps/kira-space/frontend/src/ade/v2/sessions", "features": [{"phrase": "agent session list and actions", "role": "owns"}, {"phrase": "agent session view model", "role": "owns"}, {"phrase": "task agent launch", "role": "owns"}, {"phrase": "debounce and throttle", "role": "calls"}], "evidence": {"agent session list and actions": "apps/kira-space/frontend/src/ade/v2/sessions/useSessionMenu.ts:21", "agent session view model": "apps/kira-space/frontend/src/ade/v2/sessions/sessionView.ts:44", "task agent launch": "apps/kira-space/frontend/src/ade/v2/sessions/useTaskLaunch.ts:16"}}
{"module": "apps/kira-space/frontend/src/ade/v2/settings", "features": [{"phrase": "agent settings pane with secrets", "role": "owns"}, {"phrase": "agent settings file store", "role": "calls"}, {"phrase": "agent file editor (load, save, guard)", "role": "calls"}], "evidence": {"agent settings pane with secrets": "apps/kira-space/frontend/src/ade/v2/settings/queries.ts:11"}}
{"module": "apps/kira-space/frontend/src/ade/v2/shell", "features": [{"phrase": "quick task capture", "role": "owns"}, {"phrase": "dialog and modal surface", "role": "calls"}, {"phrase": "debounce and throttle", "role": "calls"}], "evidence": {"quick task capture": "apps/kira-space/frontend/src/ade/v2/shell/AdeCaptureBox.vue:25"}}
{"module": "apps/kira-space/frontend/src/ade/v2/stage", "features": [{"phrase": "stage handover dialog", "role": "owns"}, {"phrase": "dialog and modal surface", "role": "calls"}], "evidence": {"stage handover dialog": "apps/kira-space/frontend/src/ade/v2/stage/AdeStageDialog.vue:63"}}
{"module": "apps/kira-space/frontend/src/ade/v2/state", "features": [{"phrase": "ade op progress store (loading, mirror)", "role": "owns"}, {"phrase": "ade ui stores (board, dialogs, terminals)", "role": "owns"}, {"phrase": "workflow draft store", "role": "owns"}, {"phrase": "polling timer", "role": "calls"}], "evidence": {"ade op progress store (loading, mirror)": "apps/kira-space/frontend/src/ade/v2/state/adeOps.ts:106", "ade ui stores (board, dialogs, terminals)": "apps/kira-space/frontend/src/ade/v2/state/adeBoardUi.ts:10", "workflow draft store": "apps/kira-space/frontend/src/ade/v2/state/adeWorkflowDraft.ts:28"}}
{"module": "apps/kira-space/frontend/src/ade/v2/status", "features": [{"phrase": "agents status summary", "role": "owns"}, {"phrase": "agent session view model", "role": "calls"}], "evidence": {"agents status summary": "apps/kira-space/frontend/src/ade/v2/status/agentsSummary.ts:13"}}
{"module": "apps/kira-space/frontend/src/ade/v2/updates", "features": [{"phrase": "tracked updates feed (seen marking)", "role": "owns"}, {"phrase": "tracked item update diff", "role": "calls"}], "evidence": {"tracked updates feed (seen marking)": "apps/kira-space/frontend/src/ade/v2/updates/queries.ts:9"}}
{"module": "apps/kira-space/frontend/src/ade/v2/workflows", "features": [{"phrase": "workflow graph editor canvas", "role": "owns"}, {"phrase": "workflow yaml editor with validation", "role": "owns"}, {"phrase": "workflow graph model (layout, routes, steps)", "role": "calls"}, {"phrase": "workflow step library", "role": "calls"}], "evidence": {"workflow graph editor canvas": "apps/kira-space/frontend/src/ade/v2/workflows/AdeWorkflowEditor.vue:25", "workflow yaml editor with validation": "apps/kira-space/frontend/src/ade/v2/workflows/AdeYamlPane.vue:67"}}
{"module": "apps/kira-space/frontend/src/ade/v2/workflows/inspector", "features": [{"phrase": "workflow step inspector form", "role": "owns"}], "evidence": {"workflow step inspector form": "apps/kira-space/frontend/src/ade/v2/workflows/inspector/AdeStepSettings.vue:12"}}
{"module": "apps/kira-space/frontend/src/ade/v2/workflows/statuses", "features": [{"phrase": "task status set editor", "role": "owns"}, {"phrase": "dialog and modal surface", "role": "calls"}], "evidence": {"task status set editor": "apps/kira-space/frontend/src/ade/v2/workflows/statuses/AdeTaskStatuses.vue:68"}}
{"module": "apps/kira-space/frontend/src/bridge", "features": [{"phrase": "ipc bridge client (control, data, port events)", "role": "owns"}], "evidence": {"ipc bridge client (control, data, port events)": "apps/kira-space/frontend/src/bridge/index.ts:853"}}
{"module": "apps/kira-space/frontend/src/capture", "features": [{"phrase": "hotkey chord capture", "role": "owns"}, {"phrase": "quick capture window", "role": "owns"}, {"phrase": "dom event listener", "role": "calls"}], "evidence": {"hotkey chord capture": "apps/kira-space/frontend/src/capture/chord.ts:31", "quick capture window": "apps/kira-space/frontend/src/capture/state.ts:6"}}
{"module": "apps/kira-space/frontend/src/configsync", "features": [{"phrase": "config sync review window", "role": "owns"}, {"phrase": "shared config pull from git", "role": "calls"}, {"phrase": "three-way config merge", "role": "calls"}, {"phrase": "git diff and patch", "role": "calls"}], "evidence": {"config sync review window": "apps/kira-space/frontend/src/configsync/queries.ts:26"}}
{"module": "apps/kira-space/frontend/src/openedfiles", "features": [{"phrase": "opened files window", "role": "owns"}, {"phrase": "external file open to tabs", "role": "calls"}], "evidence": {"opened files window": "apps/kira-space/frontend/src/openedfiles/OpenedFilesWindow.vue:1"}}
{"module": "apps/kira-space/frontend/src/repo", "features": [{"phrase": "repo config form editor", "role": "owns"}, {"phrase": "git panel repo list", "role": "owns"}, {"phrase": "config file form queries (file, save, form, delete)", "role": "calls"}], "evidence": {"repo config form editor": "apps/kira-space/frontend/src/repo/RepoConfigForm.vue:30", "git panel repo list": "apps/kira-space/frontend/src/repo/GitPanel.vue:22"}}
{"module": "apps/kira-space/frontend/src/repo/git", "features": [{"phrase": "git bound rpc transport (cancel, window reset)", "role": "owns"}, {"phrase": "git graph stream", "role": "owns"}, {"phrase": "git repo hold", "role": "owns"}, {"phrase": "git diff and patch", "role": "calls"}], "evidence": {"git bound rpc transport (cancel, window reset)": "apps/kira-space/frontend/src/repo/git/boundGit.ts:123", "git graph stream": "apps/kira-space/frontend/src/repo/git/graphStream.ts:36", "git repo hold": "apps/kira-space/frontend/src/repo/git/repoHolds.ts:80"}}
{"module": "apps/kira-space/frontend/src/repo/state", "features": [{"phrase": "per-repo reactive state map", "role": "owns"}, {"phrase": "repo folder list (add, watch, hide, remove)", "role": "owns"}, {"phrase": "config file form queries (file, save, form, delete)", "role": "owns"}, {"phrase": "repo worktree list", "role": "owns"}], "evidence": {"per-repo reactive state map": "apps/kira-space/frontend/src/repo/state/perRepo.ts:7", "repo folder list (add, watch, hide, remove)": "apps/kira-space/frontend/src/repo/state/reposQueries.ts:8", "config file form queries (file, save, form, delete)": "apps/kira-space/frontend/src/repo/state/repoConfigQueries.ts:23", "repo worktree list": "apps/kira-space/frontend/src/repo/state/worktreeQueries.ts:24"}}
{"module": "apps/kira-space/frontend/src/restore", "features": [{"phrase": "session restore dialog", "role": "owns"}, {"phrase": "restart session restore offers", "role": "calls"}], "evidence": {"session restore dialog": "apps/kira-space/frontend/src/restore/queries.ts:19"}}
{"module": "apps/kira-space/frontend/src/shortcuts", "features": [{"phrase": "app keyboard commands (tabs, module actions)", "role": "owns"}, {"phrase": "command palette commands", "role": "calls"}], "evidence": {"app keyboard commands (tabs, module actions)": "apps/kira-space/frontend/src/shortcuts/moduleActions.ts:49"}}
{"module": "apps/kira-space/frontend/src/state", "features": [{"phrase": "tab store and workspace tabs", "role": "owns"}, {"phrase": "app settings store (renderer)", "role": "owns"}, {"phrase": "repo file tabs open", "role": "owns"}, {"phrase": "operation log", "role": "calls"}], "evidence": {"tab store and workspace tabs": "apps/kira-space/frontend/src/state/tabs.ts:51", "app settings store (renderer)": "apps/kira-space/frontend/src/state/settings.ts:33", "repo file tabs open": "apps/kira-space/frontend/src/state/repoTabs.ts:34"}}
{"module": "apps/kira-space/frontend/src/views/repo", "features": [{"phrase": "in-editor file edit with hash-guarded save", "role": "owns"}, {"phrase": "inline git blame annotation", "role": "owns"}, {"phrase": "diff editor view (layout, navigation)", "role": "owns"}, {"phrase": "monaco model registry (uri, lifecycle)", "role": "owns"}], "evidence": {"in-editor file edit with hash-guarded save": "apps/kira-space/frontend/src/views/repo/useFileEdit.ts:42", "inline git blame annotation": "apps/kira-space/frontend/src/views/repo/useInlineBlame.ts:39", "diff editor view (layout, navigation)": "apps/kira-space/frontend/src/views/repo/useDiffEditor.ts:280", "monaco model registry (uri, lifecycle)": "apps/kira-space/frontend/src/views/repo/monaco.ts:101"}}
{"module": "apps/kira-space/frontend/src/workbench", "features": [{"phrase": "workbench shell host (modes, tab views)", "role": "owns"}, {"phrase": "window tab persistence and move", "role": "owns"}, {"phrase": "mobile device pairing", "role": "calls"}, {"phrase": "dialog and modal surface", "role": "calls"}], "evidence": {"workbench shell host (modes, tab views)": "apps/kira-space/frontend/src/workbench/host.ts:15", "window tab persistence and move": "apps/kira-space/frontend/src/workbench/tabWindowMove.ts:32"}}
{"module": "apps/kira-space/frontend/src/workbench/settings", "features": [{"phrase": "settings dialog panes", "role": "owns"}, {"phrase": "mobile access pane (qr, network trust)", "role": "owns"}, {"phrase": "app settings sections (validate, read, upsert)", "role": "calls"}, {"phrase": "polling timer", "role": "calls"}], "evidence": {"settings dialog panes": "apps/kira-space/frontend/src/workbench/settings/useAppInfo.ts:6", "mobile access pane (qr, network trust)": "apps/kira-space/frontend/src/workbench/settings/MobileAccessPane.vue:101"}}
```

Vocab after I6 (`p825/vocab.txt`):

```
agent sandbox tool denials
byte-budget lru cache
clipboard copy and read
coalesce in-flight calls
config file edit (read-modify-save with conflict retry)
config folder store (list read save hash watch)
debounce and throttle
dialog and modal surface
dom event listener
error to ipc code mapping
in-process event bus
file watching
git diff and patch
id generation
in-memory ts cache
list virtualization
local storage sync
loopback mcp http server
monaco edit keys and undoable replace
number date size formatting
path match and glob
polling timer
go string quote and escape
retry with backoff
run git command
spawn a process
studio view runtime (connection gate, runtime and page stores)
supervised process run (own session, timeout, graceful cancel)
yaml edit keeping comments
tree model
markdown render
sql query build
studio view shell
config validation
file to db projection
delete or patch record
save record
desktop app startup
single-instance lock
composition root wiring
process tree memory measure
db op scheduler (run, cancel, list running ops)
per-connection rate throttle
live adapter connect and teardown
cached db page read
agent task board
workflow run engine
agent session tracker
task branch rebase run
workflow step library
journaled multi-file write with rollback
agent api request send under policy
api variable substitution
http host allow rule
desktop notification routing
agent usage limit tracking
postman import
gated secret reveal
secret value masking in output
app menu template
native file dialog
window tab persistence and move
git window connection registry
cli locate and version probe
ttl result cache
code search over repo files
file write with base-hash conflict
repo import
app home paths and layout
shared config pull from git
three-way config merge
db connection lifecycle (connect, disconnect, test)
datagrip connection import
macos keychain password read
mcp tool call audit log
db mcp tool server
agent approval broker
statement permission gate
external editor launch
db page and count cache with generations
agent shell command parse (no eval)
command effect classification
exec rule policy (allow, ask, deny)
default file handler registration
file type extension registry
generated block splice into file
git credential prompt broker
private unix socket listener
git error classification
git repo change watch
persistent git cat-file session
paged git log walk
git output parse and argv build
git credential prompt relay
code host provider registry
code host provider via cli
code host link parse
supervised process run
git write op argv build
git progress parse
git in-progress operation detect
git path unicode normalize
git op preflight classification
git status summary
user shell script run
branch review base resolution
review comment store
line range projection across diff
git ipc method table
git repo session registry
git commit search
git auto fetch
change request sync
git op run with preflight
columnar commit store and chunk pack
credit-gated chunk stream
grpc call client
grpc schema resolve and cache
outbound http request send
native image clipboard write
kept variable store with ttl expiry
trusted lan network detect
os owner authentication prompt
pii column masking
unmasked column review
mask rule store
config folder store
mcp bearer token mint and verify
phone terminal websocket bridge
terminal output replay ring
mobile web server on lan
mobile device pairing
mobile event stream hub
external file open to tabs
operation log
git spawn recording
columnar page codec and builders
postman export
pre-connect process supervisor
validation proof session review
image format check
explain plan normalize
repo settings store
restart session restore offers
sqlite db open and migrate
mcp table allow list
task file submit pipeline
unified text diff
content-addressed blob store
task folder file store
db tree metadata cache
tracked item update diff
agent settings file store
agent launch settings prepare
agent settings render per provider
agent context file store
agent run mcp tool server
agent config import and export
agent config backup and restore
agent sandbox profile (seatbelt policy)
sandbox denial tracking
loopback connect proxy with host allowlist
window event emit (signal, broadcast)
event batch coalescing
app settings sections (validate, read, upsert)
settings leaf table store
window record store
app update check and install
release step planning (install stepping)
config secret and env reference resolve
credential shape detect
os desktop notification post
docker engine endpoint resolve (context, tls)
container log, stats and exec streams
container restore after engine restart
container edit and recreate
embedded server lifecycle
exclusive advisory file lock
file read and write seam (policy, atomic write)
go event debounce
git remote url normalize
agent provider registry
agent hook event queue
agent cli headless run
user mcp server list via agent cli
agent hook event server
mcp server install via agent cli
keep awake power assertion
iso time format and parse
byte stream line split
llm prompt registry and override store
prompt template render
prompt copy and style check
prompt size budget report
daily rolling log file
login shell argv build
login shell env probe
ordered pending queue
pending approval broker (fifo, timeout, approve/deny)
color palette names and validation
process root tracking
run outcome classification
script run lifecycle (start, stop, resume)
script schedule (cron fire)
run log store
script store and validation
secret encryption with keychain key
secret row store
app quit confirmation with flush
window open and bounds restore
sort order reindex
startup failure alert
pty terminal session
terminal move between windows (hold, adopt)
terminal escape strip and tail
rewrite protected token loss check
bounded local tool run
ndjson stdio worker process
db tls setup from sslmode
db connection config build (uri or fields)
sql identifier quoting
db column type class mapping
db read paging with cursor token
db connection set (per-database lru, single-flight dial)
json and xml beautify (lossless)
studio module boot (sync init, hydrate)
renderer debug hooks install
api collections tree view (select, drag, menu)
api variables matrix editor
push-invalidated query sync (bridge event to query refresh)
config file form queries (file, save, form, delete)
request history store (view, delete, clear)
approval review surface (per-kind renderers)
exec command token display
ipc bridge client (control, data, port events)
request status badge display
docker ui context binding
monaco editor host (completion, hover, diagnostics)
text find (pattern compile, match ranges)
large text chunked load
kept variable display (highlight, hover, expiry countdown)
reveal confirm and re-ask flow
db object tree filter and grouping
connection drag reorder
connection editor form
mask rule editor
credential paste parse
mermaid diagram render
element screenshot capture and save
command palette commands
connection state store (renderer)
conflict overwrite confirm and resend
column type icon and color
sql console run (statement split, run, explain)
sql completion and diagnostics
console text format
console transaction tracking
table definition view (columns, indexes, constraints)
document edit (editor, save, insert, delete)
immediate row mutation (insert, update, delete)
staged cell edits (pending changes, reconcile)
foreign key row preview
grid paste into cells
slickgrid cell display and editor
grpc request view
http request view
key-value pane
clipboard row formats (tsv, csv, json, insert)
edit buffer (dirty, beautify, revert)
cell value format detect
cell value codec (hex, base64, timestamp)
cell value generate
ejson document parse
document page stats worker job
document tree render
editable name-value rows table
paged view store (page, search, navigation)
in-page search with match index
column width measure
paged load run
request op lifecycle (begin, stop, fail)
request tab save
slickgrid data source and selection
grid selection copy
stream message produce and delete
filter history menu
object upload dialog
exec rule editor
studio start page
studio mcp settings panes
parse worker job queue (inline fallback, abort)
mobile app shell and routing
mobile sse stream with reconnect
mobile pairing auth state
mobile http client (json, idempotency key, 401 handler)
ade read-side push upkeep (single-flight refetch, run merge, log append)
approval kind definitions (zod payload)
agent session reply send
later shelf capture and reorder
ade plan view model (cards, groups, needs)
remote terminal websocket client (offset resume, reconnect)
ade task write mutations
desktop renderer boot and app shell
ade task server-state queries and mutations
confirm-run dialog action
agent file editor (load, save, guard)
task links and artifacts (add, edit, group)
automation script run chips
needs-you attention list
workflow graph model (layout, routes, steps)
branch graph and rebase actions
task progress walk
agent context editor pane
task details timeline and chain
task disk change accept and discard
agent prompt dialog flow (compose, deliver, launch)
agent turn completion watch
task file tree and search
needs-you item actions
rich-text notes editor (tiptap markdown)
task panel header actions
workflow step move
plan drag reorder
agent config port queries and dialogs
pull request status glyph
repos page (list navigation, config pick)
repo folder list (add, watch, hide, remove)
code review window (files, comments, host sync)
review working-tree diff marking
task run action and preview
required services gate
agent session list and actions
agent session view model
task agent launch
agent settings pane with secrets
quick task capture
stage handover dialog
ade op progress store (loading, mirror)
ade ui stores (board, dialogs, terminals)
workflow draft store
agents status summary
tracked updates feed (seen marking)
workflow graph editor canvas
workflow yaml editor with validation
workflow step inspector form
task status set editor
hotkey chord capture
quick capture window
config sync review window
opened files window
repo config form editor
git panel repo list
git bound rpc transport (cancel, window reset)
git graph stream
git repo hold
per-repo reactive state map
repo worktree list
session restore dialog
app keyboard commands (tabs, module actions)
tab store and workspace tabs
app settings store (renderer)
repo file tabs open
in-editor file edit with hash-guarded save
inline git blame annotation
diff editor view (layout, navigation)
monaco model registry (uri, lifecycle)
workbench shell host (modes, tab views)
settings dialog panes
mobile access pane (qr, network trust)
```

## Unit I7

Audit: `{"unit":"I7","agent":"a26294ec9cef07351","fresh":248763,"total":3778592,"steps":26,"model":"claude-opus-5-5","seconds":206,"codegraph":11,"forbidden":[],"cards":109,"lines":109,"missing":[],"extra":[],"dup":[],"families":0}`

Output (`p825/units/I7.jsonl`):

```jsonl
{"module": "packages/api-core/src", "features": [], "evidence": {}}
{"module": "packages/api-core/src/grpc", "features": [{"phrase": "request saved-form conversion and dirty check", "role": "owns"}, {"phrase": "request header and metadata completions", "role": "owns"}], "evidence": {"request saved-form conversion and dirty check": "packages/api-core/src/grpc/saved.ts:48", "request header and metadata completions": "packages/api-core/src/grpc/metadata.ts:44"}}
{"module": "packages/api-core/src/http", "features": [{"phrase": "api variable substitution", "role": "owns"}, {"phrase": "request header and metadata completions", "role": "owns"}], "evidence": {"api variable substitution": "packages/api-core/src/http/substitute.ts:111", "request header and metadata completions": "packages/api-core/src/http/headers.ts:137"}}
{"module": "packages/api-core/src/http/curl", "features": [{"phrase": "curl command parse and export", "role": "owns"}], "evidence": {"curl command parse and export": "packages/api-core/src/http/curl/parse.ts:681"}}
{"module": "packages/api-core/src/http/dynamic", "features": [{"phrase": "dynamic value generation (faker)", "role": "owns"}], "evidence": {"dynamic value generation (faker)": "packages/api-core/src/http/dynamic/catalog.ts:216"}}
{"module": "packages/api-core/src/http/raw", "features": [{"phrase": "raw http request text edit (generate, parse)", "role": "owns"}], "evidence": {"raw http request text edit (generate, parse)": "packages/api-core/src/http/raw/generate.ts:52"}}
{"module": "packages/api-core/src/lib", "features": [], "evidence": {}}
{"module": "packages/docker-ui/src", "features": [{"phrase": "docker ui context binding", "role": "owns"}, {"phrase": "docker resource queries", "role": "owns"}], "evidence": {"docker ui context binding": "packages/docker-ui/src/context.ts:24", "docker resource queries": "packages/docker-ui/src/queries.ts:59"}}
{"module": "packages/docker-ui/src/components", "features": [{"phrase": "docker resource views (list, detail, logs, stats)", "role": "owns"}, {"phrase": "container edit form (in-place vs recreate)", "role": "owns"}, {"phrase": "container restore after engine restart", "role": "calls"}], "evidence": {"docker resource views (list, detail, logs, stats)": "packages/docker-ui/src/components/DockerView.vue:1", "container edit form (in-place vs recreate)": "packages/docker-ui/src/components/ContainerEditView.vue:1"}}
{"module": "packages/docker-ui/src/lib", "features": [{"phrase": "container edit diff (pending changes, three-way merge)", "role": "owns"}], "evidence": {"container edit diff (pending changes, three-way merge)": "packages/docker-ui/src/lib/editDiff.ts:50"}}
{"module": "packages/docker-ui/src/state", "features": [{"phrase": "container edit draft store", "role": "owns"}, {"phrase": "container exec session store", "role": "owns"}, {"phrase": "container stats subscription", "role": "owns"}], "evidence": {"container edit draft store": "packages/docker-ui/src/state/dockerEdit.ts:25", "container exec session store": "packages/docker-ui/src/state/dockerExec.ts:15", "container stats subscription": "packages/docker-ui/src/state/useStatsSubscription.ts:10"}}
{"module": "packages/docker-ui/src/testing/ui", "features": [{"phrase": "ui test bridge mocks", "role": "owns"}], "evidence": {"ui test bridge mocks": "packages/docker-ui/src/testing/ui/dockerMock.ts:39"}}
{"module": "packages/git-core/src", "features": [], "evidence": {}}
{"module": "packages/git-core/src/detail", "features": [], "evidence": {}}
{"module": "packages/git-core/src/graph", "features": [{"phrase": "git graph lane layout", "role": "owns"}], "evidence": {"git graph lane layout": "packages/git-core/src/graph/layout.ts:13"}}
{"module": "packages/git-core/src/lib", "features": [], "evidence": {}}
{"module": "packages/git-core/src/model", "features": [{"phrase": "git diff and patch", "role": "owns"}, {"phrase": "line range projection across diff", "role": "owns"}, {"phrase": "git status summary", "role": "owns"}], "evidence": {"git diff and patch": "packages/git-core/src/model/diff.ts:63", "line range projection across diff": "packages/git-core/src/model/diff.ts:124", "git status summary": "packages/git-core/src/model/status.ts:104"}}
{"module": "packages/git-core/src/preflight", "features": [{"phrase": "git op preflight classification", "role": "owns"}], "evidence": {"git op preflight classification": "packages/git-core/src/preflight/tag.ts:29"}}
{"module": "packages/git-core/src/search", "features": [{"phrase": "git commit search", "role": "owns"}], "evidence": {"git commit search": "packages/git-core/src/search/matcher.ts:154"}}
{"module": "packages/git-core/src/settings", "features": [{"phrase": "git repo settings schema (defaults, coerce)", "role": "owns"}], "evidence": {"git repo settings schema (defaults, coerce)": "packages/git-core/src/settings/schema.ts:190"}}
{"module": "packages/git-core/src/store", "features": [{"phrase": "columnar commit store and chunk pack", "role": "owns"}], "evidence": {"columnar commit store and chunk pack": "packages/git-core/src/store/commitStore.ts:123"}}
{"module": "packages/git-core/src/testing", "features": [], "evidence": {}}
{"module": "packages/git-core/src/worktree", "features": [], "evidence": {}}
{"module": "packages/git-ipc/src", "features": [{"phrase": "git stream frame codec", "role": "owns"}, {"phrase": "git stream channel (frame delivery)", "role": "owns"}], "evidence": {"git stream frame codec": "packages/git-ipc/src/codec.ts:36", "git stream channel (frame delivery)": "packages/git-ipc/src/streamChannel.ts:50"}}
{"module": "packages/git-ipc/src/generated", "features": [], "evidence": {}}
{"module": "packages/git-ipc/src/generated/gitwire", "features": [], "evidence": {}}
{"module": "packages/git-ui/src", "features": [{"phrase": "git ui app mount", "role": "owns"}], "evidence": {"git ui app mount": "packages/git-ui/src/main.ts:60"}}
{"module": "packages/git-ui/src/bridge", "features": [{"phrase": "git bridge client (request, stream, events)", "role": "owns"}], "evidence": {"git bridge client (request, stream, events)": "packages/git-ui/src/bridge/client.ts:18"}}
{"module": "packages/git-ui/src/components", "features": [{"phrase": "commit grid view", "role": "owns"}, {"phrase": "commit detail pane", "role": "owns"}, {"phrase": "tree model", "role": "calls"}], "evidence": {"commit grid view": "packages/git-ui/src/components/CommitGrid.vue:1", "commit detail pane": "packages/git-ui/src/components/DetailPane.vue:1"}}
{"module": "packages/git-ui/src/components/dialogs", "features": [{"phrase": "git op dialogs (branch, checkout, pull, stash, tag, worktree)", "role": "owns"}, {"phrase": "git op preflight classification", "role": "calls"}], "evidence": {"git op dialogs (branch, checkout, pull, stash, tag, worktree)": "packages/git-ui/src/components/dialogs/CheckoutDialog.vue:1"}}
{"module": "packages/git-ui/src/components/review", "features": [{"phrase": "code review window (files, comments, host sync)", "role": "owns"}], "evidence": {"code review window (files, comments, host sync)": "packages/git-ui/src/components/review/ReviewView.vue:121"}}
{"module": "packages/git-ui/src/graph", "features": [{"phrase": "graph layout worker client", "role": "owns"}, {"phrase": "git graph lane layout", "role": "calls"}], "evidence": {"graph layout worker client": "packages/git-ui/src/graph/layoutClient.ts:75"}}
{"module": "packages/git-ui/src/icons", "features": [{"phrase": "file type icon mapping", "role": "owns"}], "evidence": {"file type icon mapping": "packages/git-ui/src/icons/setiFileIcon.ts:72"}}
{"module": "packages/git-ui/src/lib", "features": [{"phrase": "commit grid columns and fit", "role": "owns"}, {"phrase": "tree model", "role": "owns"}], "evidence": {"commit grid columns and fit": "packages/git-ui/src/lib/columnFit.ts:29", "tree model": "packages/git-ui/src/lib/fileTreeModel.ts:151"}}
{"module": "packages/git-ui/src/state", "features": [{"phrase": "git graph stream", "role": "owns"}, {"phrase": "change request sync", "role": "owns"}, {"phrase": "per-repo reactive state map", "role": "owns"}, {"phrase": "git op run with preflight", "role": "owns"}], "evidence": {"git graph stream": "packages/git-ui/src/state/packedStream.ts:29", "change request sync": "packages/git-ui/src/state/changeRequests.ts:46", "per-repo reactive state map": "packages/git-ui/src/state/repoStates.ts:9", "git op run with preflight": "packages/git-ui/src/state/ops.ts:105"}}
{"module": "packages/git-ui/src/testing", "features": [], "evidence": {}}
{"module": "packages/git-ui/src/theme", "features": [], "evidence": {}}
{"module": "packages/shared", "features": [{"phrase": "id generation", "role": "owns"}], "evidence": {"id generation": "packages/shared/ids.ts:44"}}
{"module": "packages/shared/domain", "features": [{"phrase": "sql statement split (quote and comment aware)", "role": "owns"}, {"phrase": "sql lexical scan and lint", "role": "owns"}, {"phrase": "pii column masking", "role": "owns"}, {"phrase": "connection uri parse and format", "role": "owns"}], "evidence": {"sql statement split (quote and comment aware)": "packages/shared/domain/sqlSplit.ts:115", "sql lexical scan and lint": "packages/shared/domain/sqlLint.ts:28", "pii column masking": "packages/shared/domain/mask.ts:295", "connection uri parse and format": "packages/shared/domain/uri.ts:14"}}
{"module": "packages/shared/protocol", "features": [{"phrase": "columnar page codec and builders", "role": "owns"}, {"phrase": "binary ipc frame decode", "role": "owns"}], "evidence": {"columnar page codec and builders": "packages/shared/protocol/page.ts:322", "binary ipc frame decode": "packages/shared/protocol/frame.ts:421"}}
{"module": "packages/shared/protocol/wire", "features": [], "evidence": {}}
{"module": "packages/theme/src", "features": [{"phrase": "name to color hue mapping", "role": "owns"}, {"phrase": "number date size formatting", "role": "owns"}], "evidence": {"name to color hue mapping": "packages/theme/src/colour.ts:29", "number date size formatting": "packages/theme/src/format.ts:12"}}
{"module": "packages/theme/src/components", "features": [{"phrase": "shared display components (empty state, chips, tooltips)", "role": "owns"}], "evidence": {"shared display components (empty state, chips, tooltips)": "packages/theme/src/components/EmptyState.vue:1"}}
{"module": "packages/theme/src/components/ui/alert", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/badge", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/button", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/card", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/checkbox", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/collapsible", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/command", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/dialog", "features": [{"phrase": "dialog and modal surface", "role": "owns"}, {"phrase": "unsaved changes discard guard", "role": "owns"}], "evidence": {"dialog and modal surface": "packages/theme/src/components/ui/dialog/DialogContent.vue:1", "unsaved changes discard guard": "packages/theme/src/components/ui/dialog/discard.ts:12"}}
{"module": "packages/theme/src/components/ui/dropdown-menu", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/empty", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/field", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/input", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/input-group", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/kbd", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/label", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/native-select", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/popover", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/progress", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/radio-group", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/resizable", "features": [{"phrase": "pane resize (drag, keyboard)", "role": "owns"}], "evidence": {"pane resize (drag, keyboard)": "packages/theme/src/components/ui/resizable/usePaneResize.ts:44"}}
{"module": "packages/theme/src/components/ui/separator", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/skeleton", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/sonner", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/switch", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/table", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/tabs", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/tags-input", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/textarea", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/toggle", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/toggle-group", "features": [], "evidence": {}}
{"module": "packages/theme/src/components/ui/tooltip", "features": [], "evidence": {}}
{"module": "packages/theme/src/i18n", "features": [{"phrase": "i18n catalog and translate (pseudo-locale)", "role": "owns"}], "evidence": {"i18n catalog and translate (pseudo-locale)": "packages/theme/src/i18n/index.ts:38"}}
{"module": "packages/theme/src/lib", "features": [], "evidence": {}}
{"module": "packages/workbench/src", "features": [{"phrase": "workbench shell host (modes, tab views)", "role": "owns"}], "evidence": {"workbench shell host (modes, tab views)": "packages/workbench/src/bootstrapShell.ts:24"}}
{"module": "packages/workbench/src/agent", "features": [{"phrase": "agent info queries", "role": "owns"}], "evidence": {"agent info queries": "packages/workbench/src/agent/agentInfo.ts:59"}}
{"module": "packages/workbench/src/approvals", "features": [{"phrase": "approval review surface (per-kind renderers)", "role": "owns"}, {"phrase": "pending approval broker (fifo, timeout, approve/deny)", "role": "calls"}], "evidence": {"approval review surface (per-kind renderers)": "packages/workbench/src/approvals/ApprovalsSurface.vue:1"}}
{"module": "packages/workbench/src/automations", "features": [{"phrase": "automations panel (script list, groups, reorder)", "role": "owns"}, {"phrase": "script run lifecycle (start, stop, resume)", "role": "calls"}], "evidence": {"automations panel (script list, groups, reorder)": "packages/workbench/src/automations/AutomationsPanel.vue:1"}}
{"module": "packages/workbench/src/automations/form", "features": [{"phrase": "script edit form (params, smart, schedule)", "role": "owns"}], "evidence": {"script edit form (params, smart, schedule)": "packages/workbench/src/automations/form/runForm.ts:64"}}
{"module": "packages/workbench/src/automations/restore", "features": [{"phrase": "run restore banner and dialog", "role": "owns"}, {"phrase": "restart session restore offers", "role": "calls"}], "evidence": {"run restore banner and dialog": "packages/workbench/src/automations/restore/restoreQueries.ts:28"}}
{"module": "packages/workbench/src/automations/run", "features": [{"phrase": "script run dialog (params, preview)", "role": "owns"}], "evidence": {"script run dialog (params, preview)": "packages/workbench/src/automations/run/runDialog.ts:18"}}
{"module": "packages/workbench/src/automations/runs", "features": [{"phrase": "script run list and log view", "role": "owns"}, {"phrase": "script run lifecycle (start, stop, resume)", "role": "calls"}, {"phrase": "operation log", "role": "calls"}], "evidence": {"script run list and log view": "packages/workbench/src/automations/runs/runsQueries.ts:43"}}
{"module": "packages/workbench/src/automations/schedule", "features": [{"phrase": "script schedule confirm and next fires", "role": "owns"}, {"phrase": "script schedule (cron fire)", "role": "calls"}], "evidence": {"script schedule confirm and next fires": "packages/workbench/src/automations/schedule/confirmDialog.ts:10"}}
{"module": "packages/workbench/src/automations/smart", "features": [{"phrase": "smart script settings (model, tools, vars)", "role": "owns"}], "evidence": {"smart script settings (model, tools, vars)": "packages/workbench/src/automations/smart/smartSettings.ts:11"}}
{"module": "packages/workbench/src/behaviour", "features": [{"phrase": "async action state (pending, error)", "role": "owns"}, {"phrase": "keyboard list navigation (active descendant, tree)", "role": "owns"}, {"phrase": "text find (pattern compile, match ranges)", "role": "owns"}, {"phrase": "clipboard copy and read", "role": "calls"}], "evidence": {"async action state (pending, error)": "packages/workbench/src/behaviour/asyncAction.ts:44", "keyboard list navigation (active descendant, tree)": "packages/workbench/src/behaviour/listNavigation.ts:156", "text find (pattern compile, match ranges)": "packages/workbench/src/behaviour/findBar.ts:7"}}
{"module": "packages/workbench/src/bridge", "features": [{"phrase": "coded error normalize", "role": "owns"}], "evidence": {"coded error normalize": "packages/workbench/src/bridge/codedError.ts:10"}}
{"module": "packages/workbench/src/components", "features": [{"phrase": "confirm dialog", "role": "owns"}, {"phrase": "context menu", "role": "owns"}, {"phrase": "operation log", "role": "calls"}, {"phrase": "text find (pattern compile, match ranges)", "role": "calls"}], "evidence": {"confirm dialog": "packages/workbench/src/components/ConfirmDialog.vue:1", "context menu": "packages/workbench/src/components/ContextMenu.vue:1"}}
{"module": "packages/workbench/src/components/pickers", "features": [{"phrase": "branch and project pickers", "role": "owns"}], "evidence": {"branch and project pickers": "packages/workbench/src/components/pickers/PickerCombobox.vue:1"}}
{"module": "packages/workbench/src/config", "features": [{"phrase": "config form draft (leaf diff to file edits)", "role": "owns"}], "evidence": {"config form draft (leaf diff to file edits)": "packages/workbench/src/config/useConfigFormDraft.ts:34"}}
{"module": "packages/workbench/src/editor", "features": [{"phrase": "monaco editor host (completion, hover, diagnostics)", "role": "owns"}, {"phrase": "monaco edit keys and undoable replace", "role": "owns"}, {"phrase": "field autocomplete ranking", "role": "owns"}], "evidence": {"monaco editor host (completion, hover, diagnostics)": "packages/workbench/src/editor/monaco.ts:38", "monaco edit keys and undoable replace": "packages/workbench/src/editor/modelEditKeys.ts:17", "field autocomplete ranking": "packages/workbench/src/editor/fieldCompletion.ts:87"}}
{"module": "packages/workbench/src/editor/monarch", "features": [{"phrase": "mongo and redis syntax highlight", "role": "owns"}], "evidence": {"mongo and redis syntax highlight": "packages/workbench/src/editor/monarch/mongo.ts:5"}}
{"module": "packages/workbench/src/lib", "features": [{"phrase": "ansi log render and tail", "role": "owns"}, {"phrase": "operation log", "role": "calls"}], "evidence": {"ansi log render and tail": "packages/workbench/src/lib/ansi.ts:19"}}
{"module": "packages/workbench/src/llmPrompts", "features": [{"phrase": "llm prompts editor pane", "role": "owns"}, {"phrase": "llm prompt registry and override store", "role": "calls"}], "evidence": {"llm prompts editor pane": "packages/workbench/src/llmPrompts/queries.ts:54"}}
{"module": "packages/workbench/src/prompt", "features": [{"phrase": "text prompt dialog", "role": "owns"}], "evidence": {"text prompt dialog": "packages/workbench/src/prompt/useTextPrompt.ts:11"}}
{"module": "packages/workbench/src/prompts", "features": [{"phrase": "app prompts host (quit, update)", "role": "owns"}], "evidence": {"app prompts host (quit, update)": "packages/workbench/src/prompts/promptsQueries.ts:32"}}
{"module": "packages/workbench/src/restore", "features": [{"phrase": "session restore dialog", "role": "owns"}], "evidence": {"session restore dialog": "packages/workbench/src/restore/RestoreDialog.vue:1"}}
{"module": "packages/workbench/src/settings", "features": [{"phrase": "font availability check", "role": "owns"}], "evidence": {"font availability check": "packages/workbench/src/settings/fonts.ts:29"}}
{"module": "packages/workbench/src/settings/fields", "features": [{"phrase": "appearance settings fields", "role": "owns"}], "evidence": {"appearance settings fields": "packages/workbench/src/settings/fields/FontFamilyField.vue:1"}}
{"module": "packages/workbench/src/shortcuts", "features": [{"phrase": "command palette commands", "role": "owns"}, {"phrase": "keyboard shortcut registry", "role": "owns"}], "evidence": {"command palette commands": "packages/workbench/src/shortcuts/palette.ts:12", "keyboard shortcut registry": "packages/workbench/src/shortcuts/useShortcut.ts:15"}}
{"module": "packages/workbench/src/state", "features": [{"phrase": "tab store and workspace tabs", "role": "owns"}, {"phrase": "operation log", "role": "owns"}, {"phrase": "terminal move between windows (hold, adopt)", "role": "owns"}, {"phrase": "app update check and install", "role": "owns"}], "evidence": {"tab store and workspace tabs": "packages/workbench/src/state/createTabsStore.ts:154", "operation log": "packages/workbench/src/state/createOpLogStore.ts:44", "terminal move between windows (hold, adopt)": "packages/workbench/src/state/createTerminalsStore.ts:91", "app update check and install": "packages/workbench/src/state/createAppUpdateStore.ts:27"}}
{"module": "packages/workbench/src/tabs", "features": [{"phrase": "tab kind registry", "role": "owns"}], "evidence": {"tab kind registry": "packages/workbench/src/tabs/types.ts:48"}}
{"module": "packages/workbench/src/terminal", "features": [{"phrase": "terminal file path links", "role": "owns"}, {"phrase": "terminal host view (xterm)", "role": "owns"}, {"phrase": "pty terminal session", "role": "calls"}], "evidence": {"terminal file path links": "packages/workbench/src/terminal/fileLinkProvider.ts:29", "terminal host view (xterm)": "packages/workbench/src/terminal/useTerminalMount.ts:44"}}
{"module": "packages/workbench/src/testing", "features": [{"phrase": "e2e app launch harness (build lock, health)", "role": "owns"}], "evidence": {"e2e app launch harness (build lock, health)": "packages/workbench/src/testing/e2eReal.ts:46"}}
{"module": "packages/workbench/src/testing/screenshots", "features": [{"phrase": "element screenshot capture and save", "role": "owns"}], "evidence": {"element screenshot capture and save": "packages/workbench/src/testing/screenshots/capture.ts:217"}}
{"module": "packages/workbench/src/testing/ui", "features": [{"phrase": "ui test bridge mocks", "role": "owns"}, {"phrase": "ui copy contract check", "role": "owns"}], "evidence": {"ui test bridge mocks": "packages/workbench/src/testing/ui/mockRuntime.ts:158", "ui copy contract check": "packages/workbench/src/testing/ui/contract.ts:56"}}
{"module": "packages/workbench/src/testing/ui/scenarios", "features": [{"phrase": "shared ui test scenarios", "role": "owns"}], "evidence": {"shared ui test scenarios": "packages/workbench/src/testing/ui/scenarios/automationsTabs.ts:26"}}
{"module": "packages/workbench/src/testing/unit", "features": [{"phrase": "unit test fakes (socket, stream, events)", "role": "owns"}], "evidence": {"unit test fakes (socket, stream, events)": "packages/workbench/src/testing/unit/fakeSocket.ts:82"}}
```

Vocab after I7 (`p825/vocab.txt`):

```
agent sandbox tool denials
byte-budget lru cache
clipboard copy and read
coalesce in-flight calls
config file edit (read-modify-save with conflict retry)
config folder store (list read save hash watch)
debounce and throttle
dialog and modal surface
dom event listener
error to ipc code mapping
in-process event bus
file watching
git diff and patch
id generation
in-memory ts cache
list virtualization
local storage sync
loopback mcp http server
monaco edit keys and undoable replace
number date size formatting
path match and glob
polling timer
go string quote and escape
retry with backoff
run git command
spawn a process
studio view runtime (connection gate, runtime and page stores)
supervised process run (own session, timeout, graceful cancel)
yaml edit keeping comments
tree model
markdown render
sql query build
studio view shell
config validation
file to db projection
delete or patch record
save record
desktop app startup
single-instance lock
composition root wiring
process tree memory measure
db op scheduler (run, cancel, list running ops)
per-connection rate throttle
live adapter connect and teardown
cached db page read
agent task board
workflow run engine
agent session tracker
task branch rebase run
workflow step library
journaled multi-file write with rollback
agent api request send under policy
api variable substitution
http host allow rule
desktop notification routing
agent usage limit tracking
postman import
gated secret reveal
secret value masking in output
app menu template
native file dialog
window tab persistence and move
git window connection registry
cli locate and version probe
ttl result cache
code search over repo files
file write with base-hash conflict
repo import
app home paths and layout
shared config pull from git
three-way config merge
db connection lifecycle (connect, disconnect, test)
datagrip connection import
macos keychain password read
mcp tool call audit log
db mcp tool server
agent approval broker
statement permission gate
external editor launch
db page and count cache with generations
agent shell command parse (no eval)
command effect classification
exec rule policy (allow, ask, deny)
default file handler registration
file type extension registry
generated block splice into file
git credential prompt broker
private unix socket listener
git error classification
git repo change watch
persistent git cat-file session
paged git log walk
git output parse and argv build
git credential prompt relay
code host provider registry
code host provider via cli
code host link parse
supervised process run
git write op argv build
git progress parse
git in-progress operation detect
git path unicode normalize
git op preflight classification
git status summary
user shell script run
branch review base resolution
review comment store
line range projection across diff
git ipc method table
git repo session registry
git commit search
git auto fetch
change request sync
git op run with preflight
columnar commit store and chunk pack
credit-gated chunk stream
grpc call client
grpc schema resolve and cache
outbound http request send
native image clipboard write
kept variable store with ttl expiry
trusted lan network detect
os owner authentication prompt
pii column masking
unmasked column review
mask rule store
config folder store
mcp bearer token mint and verify
phone terminal websocket bridge
terminal output replay ring
mobile web server on lan
mobile device pairing
mobile event stream hub
external file open to tabs
operation log
git spawn recording
columnar page codec and builders
postman export
pre-connect process supervisor
validation proof session review
image format check
explain plan normalize
repo settings store
restart session restore offers
sqlite db open and migrate
mcp table allow list
task file submit pipeline
unified text diff
content-addressed blob store
task folder file store
db tree metadata cache
tracked item update diff
agent settings file store
agent launch settings prepare
agent settings render per provider
agent context file store
agent run mcp tool server
agent config import and export
agent config backup and restore
agent sandbox profile (seatbelt policy)
sandbox denial tracking
loopback connect proxy with host allowlist
window event emit (signal, broadcast)
event batch coalescing
app settings sections (validate, read, upsert)
settings leaf table store
window record store
app update check and install
release step planning (install stepping)
config secret and env reference resolve
credential shape detect
os desktop notification post
docker engine endpoint resolve (context, tls)
container log, stats and exec streams
container restore after engine restart
container edit and recreate
embedded server lifecycle
exclusive advisory file lock
file read and write seam (policy, atomic write)
go event debounce
git remote url normalize
agent provider registry
agent hook event queue
agent cli headless run
user mcp server list via agent cli
agent hook event server
mcp server install via agent cli
keep awake power assertion
iso time format and parse
byte stream line split
llm prompt registry and override store
prompt template render
prompt copy and style check
prompt size budget report
daily rolling log file
login shell argv build
login shell env probe
ordered pending queue
pending approval broker (fifo, timeout, approve/deny)
color palette names and validation
process root tracking
run outcome classification
script run lifecycle (start, stop, resume)
script schedule (cron fire)
run log store
script store and validation
secret encryption with keychain key
secret row store
app quit confirmation with flush
window open and bounds restore
sort order reindex
startup failure alert
pty terminal session
terminal move between windows (hold, adopt)
terminal escape strip and tail
rewrite protected token loss check
bounded local tool run
ndjson stdio worker process
db tls setup from sslmode
db connection config build (uri or fields)
sql identifier quoting
db column type class mapping
db read paging with cursor token
db connection set (per-database lru, single-flight dial)
json and xml beautify (lossless)
studio module boot (sync init, hydrate)
renderer debug hooks install
api collections tree view (select, drag, menu)
api variables matrix editor
push-invalidated query sync (bridge event to query refresh)
config file form queries (file, save, form, delete)
request history store (view, delete, clear)
approval review surface (per-kind renderers)
exec command token display
ipc bridge client (control, data, port events)
request status badge display
docker ui context binding
monaco editor host (completion, hover, diagnostics)
text find (pattern compile, match ranges)
large text chunked load
kept variable display (highlight, hover, expiry countdown)
reveal confirm and re-ask flow
db object tree filter and grouping
connection drag reorder
connection editor form
mask rule editor
credential paste parse
mermaid diagram render
element screenshot capture and save
command palette commands
connection state store (renderer)
conflict overwrite confirm and resend
column type icon and color
sql console run (statement split, run, explain)
sql completion and diagnostics
console text format
console transaction tracking
table definition view (columns, indexes, constraints)
document edit (editor, save, insert, delete)
immediate row mutation (insert, update, delete)
staged cell edits (pending changes, reconcile)
foreign key row preview
grid paste into cells
slickgrid cell display and editor
grpc request view
http request view
key-value pane
clipboard row formats (tsv, csv, json, insert)
edit buffer (dirty, beautify, revert)
cell value format detect
cell value codec (hex, base64, timestamp)
cell value generate
ejson document parse
document page stats worker job
document tree render
editable name-value rows table
paged view store (page, search, navigation)
in-page search with match index
column width measure
paged load run
request op lifecycle (begin, stop, fail)
request tab save
slickgrid data source and selection
grid selection copy
stream message produce and delete
filter history menu
object upload dialog
exec rule editor
studio start page
studio mcp settings panes
parse worker job queue (inline fallback, abort)
mobile app shell and routing
mobile sse stream with reconnect
mobile pairing auth state
mobile http client (json, idempotency key, 401 handler)
ade read-side push upkeep (single-flight refetch, run merge, log append)
approval kind definitions (zod payload)
agent session reply send
later shelf capture and reorder
ade plan view model (cards, groups, needs)
remote terminal websocket client (offset resume, reconnect)
ade task write mutations
desktop renderer boot and app shell
ade task server-state queries and mutations
confirm-run dialog action
agent file editor (load, save, guard)
task links and artifacts (add, edit, group)
automation script run chips
needs-you attention list
workflow graph model (layout, routes, steps)
branch graph and rebase actions
task progress walk
agent context editor pane
task details timeline and chain
task disk change accept and discard
agent prompt dialog flow (compose, deliver, launch)
agent turn completion watch
task file tree and search
needs-you item actions
rich-text notes editor (tiptap markdown)
task panel header actions
workflow step move
plan drag reorder
agent config port queries and dialogs
pull request status glyph
repos page (list navigation, config pick)
repo folder list (add, watch, hide, remove)
code review window (files, comments, host sync)
review working-tree diff marking
task run action and preview
required services gate
agent session list and actions
agent session view model
task agent launch
agent settings pane with secrets
quick task capture
stage handover dialog
ade op progress store (loading, mirror)
ade ui stores (board, dialogs, terminals)
workflow draft store
agents status summary
tracked updates feed (seen marking)
workflow graph editor canvas
workflow yaml editor with validation
workflow step inspector form
task status set editor
hotkey chord capture
quick capture window
config sync review window
opened files window
repo config form editor
git panel repo list
git bound rpc transport (cancel, window reset)
git graph stream
git repo hold
per-repo reactive state map
repo worktree list
session restore dialog
app keyboard commands (tabs, module actions)
tab store and workspace tabs
app settings store (renderer)
repo file tabs open
in-editor file edit with hash-guarded save
inline git blame annotation
diff editor view (layout, navigation)
monaco model registry (uri, lifecycle)
workbench shell host (modes, tab views)
settings dialog panes
mobile access pane (qr, network trust)
request saved-form conversion and dirty check
request header and metadata completions
curl command parse and export
dynamic value generation (faker)
raw http request text edit (generate, parse)
docker resource queries
docker resource views (list, detail, logs, stats)
container edit form (in-place vs recreate)
container edit diff (pending changes, three-way merge)
container edit draft store
container exec session store
container stats subscription
ui test bridge mocks
git graph lane layout
git repo settings schema (defaults, coerce)
git stream frame codec
git stream channel (frame delivery)
git ui app mount
git bridge client (request, stream, events)
commit grid view
commit detail pane
git op dialogs (branch, checkout, pull, stash, tag, worktree)
graph layout worker client
file type icon mapping
commit grid columns and fit
sql statement split (quote and comment aware)
sql lexical scan and lint
connection uri parse and format
binary ipc frame decode
name to color hue mapping
shared display components (empty state, chips, tooltips)
unsaved changes discard guard
pane resize (drag, keyboard)
i18n catalog and translate (pseudo-locale)
agent info queries
automations panel (script list, groups, reorder)
script edit form (params, smart, schedule)
run restore banner and dialog
script run dialog (params, preview)
script run list and log view
script schedule confirm and next fires
smart script settings (model, tools, vars)
async action state (pending, error)
keyboard list navigation (active descendant, tree)
coded error normalize
confirm dialog
context menu
branch and project pickers
config form draft (leaf diff to file edits)
field autocomplete ranking
mongo and redis syntax highlight
ansi log render and tail
llm prompts editor pane
text prompt dialog
app prompts host (quit, update)
font availability check
appearance settings fields
keyboard shortcut registry
tab kind registry
terminal file path links
terminal host view (xterm)
e2e app launch harness (build lock, health)
ui copy contract check
shared ui test scenarios
unit test fakes (socket, stream, events)
```

## Cross-compare setup (step 3)

Throwaway files, rebuilt by rerunning (no commit): `bun p825/group.ts` (397 modules, 59 groups: go 33, ts 26),
`bun p825/slicex.ts` (feature tables `p825/slices/X-<lang>.md`, group slices `X-<lang>-groups.json`),
`p825/render-x.sh` (prompts `p825/prompts/X-go.md`, `X-ts.md` from `prompts/cross.md`).
Slices: X-go 30,113 bytes (36 empty modules and 5 unmatched calls-only phrases dropped), X-ts 36,158 bytes
(42 empty modules and 49 unmatched calls-only phrases dropped). `audit.ts` for `X-*` units checks parse,
family modules and owners exist in the table, at least 2 owns members, lang, codegraph calls. `log.sh X-go <agent>`
appends the section (no vocab dump for X units).

## Unit X-go

Audit: `{"unit":"X-go","agent":"aa9187a5a235b311e","fresh":165710,"total":2749451,"steps":21,"model":"claude-opus-5-5","seconds":84,"codegraph":13,"forbidden":[],"lines":6,"parseErr":0,"families":4,"notes":2,"unknownModules":[],"fewOwners":[],"badLang":[],"stray":0}`

Output (`p825/units/X-go.jsonl`):

```jsonl
{"family":"secret-mask-forms","feature":"secret value masking in output","lang":"go","members":[{"module":"internal/secrets","how":"owns"},{"module":"apps/kira-space/internal/apivars","how":"owns"},{"module":"apps/kira-space/internal/keptvars","how":"owns"}],"owner":"internal/secrets","evidence":"internal/secrets/mask.go:17 NewMasker, apps/kira-space/internal/apivars/mask.go:21 ReplacerPairs, apps/kira-space/internal/keptvars/forms.go:72 forms + :102 SecretPairs; each expands a secret into its echo spellings (raw, JSON-escaped, url.QueryEscape/PathEscape, base64), sorts longest-first and builds its own strings.Replacer"}
{"family":"reveal-gate-outcome","feature":"gated secret reveal","lang":"go","members":[{"module":"apps/kira-space/internal/connections","how":"owns"},{"module":"apps/kira-space/internal/apivars","how":"owns"},{"module":"apps/kira-space/internal/localauth","how":"calls"}],"owner":"apps/kira-space/internal/localauth","evidence":"apps/kira-space/internal/connections/service.go:69 revealOutcome* consts + :471 switch over localauth.GateOutcome; apps/kira-space/internal/apivars/reveal.go:16 Outcome* consts (comment: redeclared rather than imported) + :71 same switch; both repeat the four-outcome wire vocabulary, error/cancel/confirm mapping and slog lines on top of localauth.Gated"}
{"family":"journaled-multi-file-write","feature":"journaled multi-file write with rollback","lang":"go","members":[{"module":"apps/kira-space/internal/adeflow","how":"owns"},{"module":"apps/kira-space/internal/configsync","how":"owns"}],"owner":"internal/configfs","evidence":"apps/kira-space/internal/adeflow/rename.go:187 writeJournal + :309 renameStep (backup, single-slot JSON journal, write, finish, drop journal, recover on restart); apps/kira-space/internal/configsync/apply.go:236 commit + :275 writeJournal + :360 rollback (backup, JSON journal, write files, committed journal, rollback/Recover); each hand-rolls the backup-journal-write-recover lifecycle over fileservice"}
{"family":"blocking-approval-broker","feature":"pending approval broker (fifo, timeout, approve/deny)","lang":"go","members":[{"module":"internal/pairing","how":"owns"},{"module":"apps/kira-space/internal/dbmcp","how":"owns"},{"module":"internal/approvals","how":"calls"}],"owner":"internal/pairing","evidence":"internal/pairing/pairing.go:134 Broker.Request and apps/kira-space/internal/dbmcp/approval.go:337 ApprovalBroker each keep a notify.PendingQueue, mint request id and deadline, block the caller on a result channel, resolve Approved/Denied/TimedOut/Aborted (queue full, shutdown, abandon), open/close router prompts and emit snapshots; internal/approvals/queue.go:169 only routes answers"}
{"note":"cross-lang mirror","go":"apps/kira-space/internal/gitpreflight/operation.go:8","ts":"@kira/git-ipc InProgressKind / InProgressOperation","detail":"InProgressKind union and InProgressOperation fields kept by hand on both sides (Go comment: mirrors @kira/git-ipc)"}
{"note":"cross-lang mirror","go":"apps/kira-space/internal/connections/service.go:61","ts":"apps/kira-space/frontend/src/studio/project/state/connectionReveal.ts:5","detail":"ConnectionRevealResult retypes RevealResult fields and the four outcome strings by hand"}
```

## Unit X-ts

Audit: `{"unit":"X-ts","agent":"a7e372eb12896f26c","fresh":213041,"total":4766748,"steps":30,"model":"claude-opus-5-5","seconds":134,"codegraph":20,"forbidden":[],"lines":8,"parseErr":0,"families":6,"notes":2,"unknownModules":[],"fewOwners":[],"badLang":[],"stray":0}`

Output (`p825/units/X-ts.jsonl`):

```jsonl
{"family": "config file queries", "feature": "config file form queries (file, save, form, delete)", "lang": "ts", "members": [{"module": "apps/kira-space/frontend/src/studio/api/state", "how": "owns"}, {"module": "apps/kira-space/frontend/src/studio/state", "how": "owns"}, {"module": "apps/kira-space/frontend/src/repo/state", "how": "owns"}, {"module": "apps/kira-space/frontend/src/repo", "how": "calls"}, {"module": "packages/workbench/src/config", "how": "calls"}], "owner": "packages/workbench/src/config", "evidence": "apps/kira-space/frontend/src/studio/api/state/apiFileQueries.ts:12 (useApiFile, useSaveApiFile:23 setQueryData+invalidate, useApiForm:38) and apps/kira-space/frontend/src/studio/state/connectionConfig.ts:29 (useConnectionFile, useSaveConnectionFile:40, useConnectionForm:55) are line-for-line copies of file query keyed by name, hash-guarded save that seeds the file cache then invalidates the view, stateless form mutation returning mutateAsync; apps/kira-space/frontend/src/repo/state/repoConfigQueries.ts:16 (useRepoConfigFile, useSaveRepoConfigFile:23) repeats file query and save-then-invalidate. Bridge side repeats the FormEdit wire map (edits.map path/value ?? null/unset) per service."}
{"family": "secret reveal re-ask", "feature": "reveal confirm and re-ask flow", "lang": "ts", "members": [{"module": "apps/kira-space/frontend/src/studio/api", "how": "owns"}, {"module": "apps/kira-space/frontend/src/studio/project/state", "how": "owns"}, {"module": "apps/kira-space/frontend/src/studio/kept", "how": "calls"}], "owner": "apps/kira-space/frontend/src/studio/api", "evidence": "apps/kira-space/frontend/src/studio/api/reveal.ts:7 runReveal switches revealed/cancelled/confirmation-required/error, asks useConfirmDialogStore, re-calls with confirmed=true; apps/kira-space/frontend/src/studio/project/state/connectionReveal.ts:11 revealConnectionSecret re-implements the same outcome switch, confirm dialog and recursive confirmed=true re-ask instead of calling runReveal (kept/useKeptReveal.ts:22 already calls runReveal)."}
{"family": "conflict overwrite resend", "feature": "conflict overwrite confirm and resend", "lang": "ts", "members": [{"module": "apps/kira-space/frontend/src/studio/state", "how": "owns"}, {"module": "apps/kira-space/frontend/src/studio/views/shared", "how": "owns"}, {"module": "apps/kira-space/frontend/src/studio/views/shared/keyvalue", "how": "calls"}], "owner": "apps/kira-space/frontend/src/studio/state", "evidence": "apps/kira-space/frontend/src/studio/state/guardedSavedWrite.ts:6 try guarded write, on isChangedConflict ask confirmOverwrite(errorText(err)), declined returns undefined, else resend unguarded; apps/kira-space/frontend/src/studio/views/shared/immediateMutation.ts:36-43 repeats the same try / (when ?? isChangedConflict) / (confirm ?? confirmOverwrite)(errorText) / resend overwrite.ops sequence inline."}
{"family": "hash-guarded draft save", "feature": "hash-guarded draft save (conflict, overwrite, reload)", "lang": "ts", "members": [{"module": "packages/workbench/src/behaviour", "how": "owns"}, {"module": "apps/kira-space/frontend/src/views/repo", "how": "owns"}, {"module": "apps/kira-space/frontend/src/ade/v2/agents", "how": "calls"}, {"module": "packages/workbench/src/config", "how": "calls"}], "owner": "packages/workbench/src/behaviour", "evidence": "packages/workbench/src/behaviour/guardedDraft.ts:57 useGuardedDraft: write(value, baseHash), adopt new hash, keep dirty when typed during write, isConflict state, overwrite = refetch hash then save, reload = resetTo(refetch); apps/kira-space/frontend/src/views/repo/useFileEdit.ts:181 persist/save/overwrite:209/reload:224 re-implement the same lifecycle (baseHash write, version check for typing during write, isConflict to conflict state, overwrite takes fresh hash then forces save, reload syncs buffer) over a Monaco model and useFileEditStore instead of passing state/key/adopt to useGuardedDraft."}
{"family": "search pattern compile", "feature": "search pattern compile (match case, whole word, regex)", "lang": "ts", "members": [{"module": "packages/git-core/src/search", "how": "owns"}, {"module": "apps/kira-space/frontend/src/studio/editor", "how": "owns"}], "owner": "packages/git-core/src/search", "evidence": "packages/git-core/src/search/query.ts:51 compileQuery and apps/kira-space/frontend/src/studio/editor/searchPattern.ts:19 compileSearchPattern each hold their own escapeRegExp (query.ts:39, searchPattern.ts:11) and turn text plus caseSensitive/wholeWord/regex toggles into a RegExp; whole-word rules diverge (lookaround vs bare \\b) and error handling differs (never throws vs throws)."}
{"family": "ade task card model", "feature": "ade plan view model (cards, groups, needs)", "lang": "ts", "members": [{"module": "apps/kira-space/frontend/src/ade/v2/plan", "how": "owns"}, {"module": "apps/kira-space/frontend/mobile/state", "how": "owns"}, {"module": "apps/kira-space/frontend/mobile/screens", "how": "calls"}, {"module": "apps/kira-space/frontend/src/ade/v2/later", "how": "calls"}], "owner": "apps/kira-space/frontend/src/ade/v2/plan", "evidence": "apps/kira-space/frontend/src/ade/v2/plan/usePlanModel.ts:247 buildCard and apps/kira-space/frontend/mobile/state/useAgentsModel.ts:179-243 each assemble a task card from the same inputs (statusOf, isBlocked, taskCell action, buildStepBlocks, taskTitle, hueOfSlot, taskSessionsOf, needs attention lookup, repo label set) with their own loop; mobile also keeps its own dayLabel (useAgentsModel.ts:95) beside board/calendar.ts:133 dayLabel."}
{"note": "cross-lang mirror", "go": "apps/kira-space/internal/gitsearch/query.go:76", "ts": "packages/git-core/src/search/query.ts:51", "detail": "patternSource ports compileQuery by hand (escape set, whole-word lookaround/\\b choice, hex sha-prefix test 4..40); the two must change together."}
{"note": "cross-lang mirror", "go": "internal/approvals Kind* constants; apps/kira-space/internal/mobileweb/approvals.go", "ts": "apps/kira-space/frontend/src/ade/v2/request/kinds.ts:7; apps/kira-space/frontend/mobile/approvals/kinds.ts:7", "detail": "approval kind ids ('details.edit', 'task.create') and the mobile allowlist are hand-copied string keys of the Go kind constants and mobileweb allowlist."}
```

## Pool and ranking (step 4)

Script `p825/pool.ts` (source below), pool file `scripts/dedup/testdata/features/families.json` (pilot pool copied aside to `families.pilot.json`), details in `p825/pool.json`. `bun p825/pool.ts` is deterministic on HEAD.

Pool: 43 families after exclusions, go 17, ts 26. Input entries 54 (X-go 4, X-ts 6, S1/S2 top 12 per lang = 24, S5 clone groups 3 go + 12 ts = 15, seeds 5: seed 1 split per lang). After Jaccard union 49, after exclusions 43.

Rules as built:

- Rank = sum(min(2000, lines of owning member)) x owning members. Map-arm and clone entries count every member as owning; X families and seeds count `owns` members only (`calls` members and the owner stay in the dossier). Ties by arm count, then name. Owned lines column = the sum.
- Union by member-set Jaccard >= 0.5 per lang (`unite` logic of `features.ts`); hand-checked sets (X, seed) lead the merge so their member sets survive, arms and signals join. Seed 1 ts merged into X-ts `config file queries` (j 0.83).
- Exclusions: dropped when every member sits in one pilot family set (any status), or a fixed pilot family with Jaccard >= 0.5; a not-dup family returns when a member outside its set joins. Seeds bypass both (seed 1 is not D001, seed 2 is the known open lead). Primitives rows: map-arm and clone entries dropped when `guardOf` reports every member guarded (map arm `finalize` already dropped 6). X families and seeds are kept even on a `guardOf` word hit, since its prefix word match flagged `config file form queries` as the `format` row.
- Escape: set when a primitives.md family id matches the family words exactly and some member does not reach its seam (`reachesSeam`); X families and seeds only by hand (seed 2, `process-run`, suspected until the judge confirms). Judges set the real `escape` field.
- Confirmed function-level clusters (P813/P814) are not used to drop families: pool entries are module sets and the dossier shows HEAD code.
- Seed members found with `codegraph_explore` on the chapter worktree: seed 1 go repocfg, apifiles, connfiles, scripts, agentcfg (+configfs as seam); seed 1 ts repo/state, studio/api/state, studio/state (+repo, workbench config, shared domain); seed 2 gitclient, githost/github, toolexec (+procgroup as seam); seed 3 repo, ade/v2 settings, context, workflows, agents (+workbench config); seed 4 git-ui dialogs, workbench components (`SettingsShell` `diffSection` is a second diff-draft loop).
- Dossiers: all 43 render, largest 15,537 bytes (limit 40,000).

Ranked pool (a/ = apps/kira-space/; members = total modules in dossier, owning = rank members):

| id | name | lang | members | owning | owned lines | arms | rank | escape |
|---|---|---|---|---|---|---|---|---|
| F001 | co-use configfs (ade,adeflow+7) | go | 9 | 9 | 16994 | map | 152946 | - |
| F002 | co-use adapters+page (clickhouse,kafka+7) | go | 9 | 9 | 15597 | map | 140373 | - |
| F003 | co-use adapters+page (kafka,mongo+6) | go | 8 | 8 | 14144 | map | 113152 | - |
| F004 | co-use members (console,grid+5) | ts | 7 | 7 | 10960 | map | 76720 | - |
| F005 | co-use editor (files,editor+5) | ts | 7 | 7 | 8125 | map | 56875 | - |
| F006 | co-use members (request,state+4) | ts | 6 | 6 | 8362 | map | 50172 | - |
| F007 | config-file-view-save | go | 6 | 5 | 8665 | seed | 43325 | - |
| F008 | co-use toolexec+loginshell (cliprobe,docker+4) | go | 6 | 6 | 7111 | map | 42666 | singleflight |
| F009 | co-use adapters+page (clickhouse,mongo+2) | go | 4 | 4 | 8000 | map,clone | 32000 | - |
| F010 | co-use shared+page (console,grid+2) | ts | 4 | 4 | 8000 | map,clone | 32000 | - |
| F011 | co-use adapters+page (clickhouse,mysqlfamily+2) | go | 4 | 4 | 8000 | map | 32000 | - |
| F012 | co-use palette+sqlb (bridge,connfiles+2) | go | 4 | 4 | 8000 | map | 32000 | - |
| F013 | co-use sqlb (bridge,repos+2) | go | 4 | 4 | 6511 | map | 26044 | - |
| F014 | co-use tokenauth (dbmcp,mcpauth+2) | go | 4 | 4 | 6229 | map | 24916 | - |
| F015 | co-use adapters+page (mongo,redis+2) | go | 4 | 4 | 6108 | map | 24432 | - |
| F016 | co-use members (src,gitwire+2) | ts | 4 | 4 | 6013 | map | 24052 | - |
| F017 | config-editor-panes | ts | 6 | 5 | 4473 | seed | 22365 | - |
| F018 | co-use shared+editor (console,grpcrequest+1) | ts | 3 | 3 | 6000 | map,clone | 18000 | - |
| F019 | co-use slick (console,grid+1) | ts | 3 | 3 | 6000 | map | 18000 | - |
| F020 | co-use members (ui,screenshots+2) | ts | 4 | 4 | 4466 | map | 17864 | - |
| F021 | co-use state+resizable (files,panel+1) | ts | 3 | 3 | 5409 | map | 16227 | - |
| F022 | co-use agent+automations (sessions,workbench+1) | ts | 3 | 3 | 4750 | map | 14250 | - |
| F023 | config-file-queries / config-file-view-save | ts | 5 | 3 | 4729 | x,seed | 14187 | - |
| F024 | process-run-remaining | go | 4 | 3 | 3156 | seed | 9468 | process-run |
| F025 | co-use plan+state (panel,run+1) | ts | 3 | 3 | 2797 | map | 8391 | - |
| F026 | clone git-ui/src/lib<>git-ui/src/state | ts | 2 | 2 | 4000 | clone | 8000 | - |
| F027 | clone studio/views/console<>studio/views/shared | ts | 2 | 2 | 4000 | clone | 8000 | - |
| F028 | conflict-overwrite-resend | ts | 3 | 2 | 4000 | x | 8000 | - |
| F029 | hash-guarded-draft-save | ts | 4 | 2 | 4000 | x | 8000 | - |
| F030 | journaled-multi-file-write | go | 3 | 2 | 4000 | x | 8000 | - |
| F031 | settings-draft-diff-patch | ts | 2 | 2 | 3744 | seed | 7488 | - |
| F032 | secret-mask-forms | go | 3 | 3 | 2226 | x | 6678 | - |
| F033 | clone git-core/src/model<>git-ipc/src | ts | 2 | 2 | 3007 | clone | 6014 | - |
| F034 | clone git-core/src/store<>git-ipc/src | ts | 2 | 2 | 3004 | clone | 6008 | - |
| F035 | secret-reveal-re-ask | ts | 3 | 2 | 2724 | x | 5448 | - |
| F036 | ade-task-card-model | ts | 4 | 2 | 2661 | x | 5322 | - |
| F037 | clone studio/workbench/exec<>git-ui/src/components/dialogs | ts | 2 | 2 | 2376 | clone | 4752 | - |
| F038 | blocking-approval-broker | go | 3 | 2 | 2362 | x | 4724 | - |
| F039 | clone git-core/src/preflight<>git-ipc/src | ts | 2 | 2 | 2162 | clone | 4324 | - |
| F040 | reveal-gate-outcome | go | 3 | 2 | 2061 | x | 4122 | - |
| F041 | clone internal/agentcfg<>internal/agentctx | go | 2 | 2 | 1571 | clone | 3142 | - |
| F042 | search-pattern-compile | ts | 2 | 2 | 1383 | x | 2766 | - |
| F043 | clone workbench/src/automations/run<>workbench/src/automations/schedule | ts | 2 | 2 | 1199 | clone | 2398 | - |

Member modules per family:

- F001: a/internal/ade, a/internal/adeflow, a/internal/apifiles, a/internal/configsync, a/internal/proof, a/internal/repocfg, a/internal/taskfiles, internal/agentport, internal/configfs
- F002: a/internal/adapters/clickhouse, a/internal/adapters/kafka, a/internal/adapters/mongo, a/internal/adapters/mysqlfamily, a/internal/adapters/postgres, a/internal/adapters/redis, a/internal/adapters/s3, a/internal/adapters/sqlite, a/internal/adapters/sqs
- F003: a/internal/adapters/kafka, a/internal/adapters/mongo, a/internal/adapters/mysqlfamily, a/internal/adapters/postgres, a/internal/adapters/redis, a/internal/grpcclient, a/internal/httpclient, internal/docker
- F004: a/frontend/src/studio/views/console, a/frontend/src/studio/views/grid, a/frontend/src/studio/views/grid/slick, a/frontend/src/studio/views/shared/slick, packages/git-ui/src/components, packages/git-ui/src/graph, packages/git-ui/src/lib
- F005: a/frontend/src/ade/v2/files, a/frontend/src/studio/editor, a/frontend/src/studio/views/httprequest, a/frontend/src/views/repo, packages/workbench/src/editor, packages/workbench/src/editor/monarch, packages/workbench/src/llmPrompts
- F006: a/frontend/src/ade/v2/request, a/frontend/src/state, a/frontend/src/studio/approvals, a/frontend/src/views/repo, packages/shared, packages/shared/domain
- F007: a/internal/apifiles, a/internal/connfiles, a/internal/repocfg, internal/agentcfg, internal/configfs (calls), internal/scripts
- F008: a/internal/cliprobe, internal/docker, internal/harness, internal/harness/claude, internal/harness/claude/mcpinstall, internal/harness/opencode
- F009: a/internal/adapters/clickhouse, a/internal/adapters/mongo, a/internal/adapters/mysqlfamily, a/internal/adapters/postgres
- F010: a/frontend/src/studio/views/console, a/frontend/src/studio/views/grid, a/frontend/src/studio/views/grpcrequest, a/frontend/src/studio/views/stream
- F011: a/internal/adapters/clickhouse, a/internal/adapters/mysqlfamily, a/internal/adapters/redis, a/internal/adapters/sqlite
- F012: a/internal/bridge, a/internal/connfiles, a/internal/storage/repos, internal/scripts
- F013: a/internal/bridge, a/internal/storage/repos, internal/scriptruns, internal/secrets
- F014: a/internal/dbmcp, a/internal/mcpauth, a/internal/mobileweb, internal/agentmcp
- F015: a/internal/adapters/mongo, a/internal/adapters/redis, a/internal/adapters/s3, a/internal/adapters/sqs
- F016: packages/git-ipc/src, packages/git-ipc/src/generated/gitwire, packages/shared/protocol, packages/shared/protocol/wire
- F017: a/frontend/src/ade/v2/agents, a/frontend/src/ade/v2/context, a/frontend/src/ade/v2/settings, a/frontend/src/ade/v2/workflows, a/frontend/src/repo, packages/workbench/src/config (calls)
- F018: a/frontend/src/studio/views/console, a/frontend/src/studio/views/grpcrequest, a/frontend/src/studio/views/httprequest
- F019: a/frontend/src/studio/views/console, a/frontend/src/studio/views/grid, packages/git-ui/src/components
- F020: packages/docker-ui/src/testing/ui, packages/workbench/src/testing/screenshots, packages/workbench/src/testing/ui, packages/workbench/src/testing/ui/scenarios
- F021: a/frontend/src/ade/v2/files, a/frontend/src/ade/v2/panel, a/frontend/src/ade/v2/review
- F022: a/frontend/src/ade/v2/sessions, a/frontend/src/workbench, packages/workbench/src/automations/form
- F023: a/frontend/src/repo (calls), a/frontend/src/repo/state, a/frontend/src/studio/api/state, a/frontend/src/studio/state, packages/workbench/src/config (calls)
- F024: a/internal/gitclient, a/internal/githost/github, internal/procgroup (calls), internal/toolexec
- F025: a/frontend/src/ade/v2/panel, a/frontend/src/ade/v2/run, a/frontend/src/ade/v2/services
- F026: packages/git-ui/src/lib, packages/git-ui/src/state
- F027: a/frontend/src/studio/views/console, a/frontend/src/studio/views/shared
- F028: a/frontend/src/studio/state, a/frontend/src/studio/views/shared, a/frontend/src/studio/views/shared/keyvalue (calls)
- F029: a/frontend/src/ade/v2/agents (calls), a/frontend/src/views/repo, packages/workbench/src/behaviour, packages/workbench/src/config (calls)
- F030: a/internal/adeflow, a/internal/configsync, internal/configfs (calls)
- F031: packages/git-ui/src/components/dialogs, packages/workbench/src/components
- F032: a/internal/apivars, a/internal/keptvars, internal/secrets
- F033: packages/git-core/src/model, packages/git-ipc/src
- F034: packages/git-core/src/store, packages/git-ipc/src
- F035: a/frontend/src/studio/api, a/frontend/src/studio/kept (calls), a/frontend/src/studio/project/state
- F036: a/frontend/mobile/screens (calls), a/frontend/mobile/state, a/frontend/src/ade/v2/later (calls), a/frontend/src/ade/v2/plan
- F037: a/frontend/src/studio/workbench/exec, packages/git-ui/src/components/dialogs
- F038: a/internal/dbmcp, internal/approvals (calls), internal/pairing
- F039: packages/git-core/src/preflight, packages/git-ipc/src
- F040: a/internal/apivars, a/internal/connections, a/internal/localauth (calls)
- F041: internal/agentcfg, internal/agentctx
- F042: a/frontend/src/studio/editor, packages/git-core/src/search
- F043: packages/workbench/src/automations/run, packages/workbench/src/automations/schedule

Union merges:

- ts config-file-view-save [seed] -> config-file-queries [x] j=0.83
- go clone internal/adapters/mysqlfamily<>internal/adapters/postgres [clone] -> co-use adapters+page (clickhouse,mongo+2) [map] j=0.50
- ts clone studio/views/grpcrequest<>studio/views/httprequest [clone] -> co-use shared+editor (console,grpcrequest+1) [map] j=0.67
- ts clone studio/views/console<>studio/views/grid [clone] -> co-use shared+page (console,grid+2) [map] j=0.50
- go clone internal/harness/claude<>internal/harness/opencode [clone] -> co-use loginshell+procgroup (gitprepare,claude+2) [map] j=0.50

Dropped by exclusions:

- go co-use sqlb (apifiles,connfiles+7) [map] 9 members: D007 sql-grouping-a (not-dup)
- ts co-use page+shared (browse,console+4) [map] 6 members: D010 studio-view-shell (not-dup)
- go co-use loginshell+procgroup (gitprepare,claude+2) [map,clone] 4 members: D002 process-run (fixed)
- ts clone studio/views/documents<>studio/views/grid [clone] 2 members: D010 studio-view-shell (not-dup)
- ts clone studio/api<>studio/project [clone] 2 members: D003 tree-model (not-dup)
- ts clone ade/v2/context<>ade/v2/settings [clone] 2 members: D016 monaco-edit-keys (fixed)

Cross-lang mirror notes (not families, from X-go and X-ts):

- go a/internal/gitpreflight/operation.go:8 mirrors ts `@kira/git-ipc` InProgressKind / InProgressOperation
- go a/internal/connections/service.go:61 mirrors ts a/frontend/src/studio/project/state/connectionReveal.ts:5 (ConnectionRevealResult, four outcome strings)
- go a/internal/gitsearch/query.go:76 patternSource mirrors ts packages/git-core/src/search/query.ts:51 compileQuery
- go internal/approvals Kind* and a/internal/mobileweb/approvals.go mirror ts a/frontend/src/ade/v2/request/kinds.ts:7 and a/frontend/mobile/approvals/kinds.ts:7

Judge cap: 1,000,000 fresh, estimate 60k-120k each. At the high-end rule (spent + 120k <= cap) 8 judges fit, F001 to F008; the plan table's 10 needs 100k average. Everything past that is the unjudged tail. Seeds rank F007 (seed 1 go), F017, F023, F024, F031, so only F007 falls inside 8 judges; F001 to F003 are large adapter and sqlb co-use sets that are likely interface-parallel. The main session may reorder judging toward the seeds (order is its call).

Throwaway patches added in step 4 (to the section Patches set):

```diff
featscan.ts: -function reachesSeam(   +export function reachesSeam(
features.ts:422 (dossierOf): treeSource(ROOT) -> treeSource(process.env.P825_TREE ?? ROOT)
```

Source `p825/pool.ts`:

```ts
// P825 step 4: pool, exclusions, ranking. Run: bun p825/pool.ts  (P825_TREE defaults to the chapter worktree)
import { readFileSync, writeFileSync } from 'node:fs';
import { finalize, jaccard, s1, s2 } from '../scripts/dedup/featarm';
import { FAMILIES } from '../scripts/dedup/families';
import { guardOf, loadCalls, reachesSeam, scanSource, treeSource } from '../scripts/dedup/featscan';

const W = process.env.P825_TREE ?? '/home/user/kira-space/.claude/worktrees/v0330';
const D = '/tmp/kira-p825-map/p825';
const OUT = '/tmp/kira-p825-map/scripts/dedup/testdata/features/families.json';
const scan = scanSource(treeSource(W));
const calls = loadCalls(scan, W);
const A = 'apps/kira-space/';
const FE = `${A}frontend/src/`;
const RANK_CAP = 2000;

type Lang = 'go' | 'ts';
interface Entry {
  id: string;
  name: string;
  lang: Lang;
  packages: string[];
  owning: string[];
  arms: string[];
  signals: string[];
  caps: string[];
  words: string[];
  rank: number;
  keep?: boolean;
  escape?: string;
}

const words = (s: string): string[] => [...new Set(s.toLowerCase().split(/[^a-z0-9]+/).filter((w) => w.length >= 2))];
const linesOf = (d: string): number => scan.modules.get(d)?.lines ?? 0;
const rankOf = (owning: string[]): number => owning.reduce((s, d) => s + Math.min(RANK_CAP, linesOf(d)), 0) * owning.length;
const missing: string[] = [];
const has = (d: string): boolean => {
  const ok = scan.modules.has(d);
  if (!ok) missing.push(d);
  return ok;
};

const mk = (e: Omit<Entry, 'rank' | 'id'>): Entry => {
  const packages = [...new Set(e.packages)].filter(has);
  const owning = [...new Set(e.owning)].filter((d) => packages.includes(d));
  return { ...e, id: '', packages: packages.sort(), owning: owning.sort(), rank: rankOf(owning) };
};

const symsOf = (ev: string): string[] => [...new Set([...ev.matchAll(/:\d+(?:-\d+)?\)?\s*\(?([A-Za-z_]\w{3,})/g)].map((m) => m[1]))];
const all: Entry[] = [];

// X-go, X-ts families.
for (const lang of ['go', 'ts'] as const) {
  const lines = readFileSync(`${D}/units/X-${lang}.jsonl`, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
  for (const f of lines.filter((o) => o.family)) {
    const owning = f.members.filter((m: { how: string }) => m.how === 'owns').map((m: { module: string }) => m.module);
    const packages = [...f.members.map((m: { module: string }) => m.module), f.owner];
    all.push(mk({ name: String(f.family).trim().replace(/\s+/g, '-'), lang, packages, owning, arms: ['x'],
      signals: [`x ${f.feature}`, ...symsOf(f.evidence).map((s) => `x ref #${s}`)], caps: [], words: words(`${f.family} ${f.feature}`) }));
  }
}

// Map arm S1/S2 (top 12 per lang, finalize order = its rank), recomputed for caps and words.
const raws = [...s1(scan).raws, ...s2(scan, calls)];
const pool = finalize(scan, raws, calls);
for (const lang of ['go', 'ts'] as const)
  for (const c of pool.candidates.filter((x) => x.lang === lang).slice(0, 12)) {
    const count = new Map<string, number>();
    for (const s of c.signals) for (const m of s.matchAll(/([\w./-]+)#\w+/g)) count.set(m[1], (count.get(m[1]) ?? 0) + 1);
    const top = [...count].sort((a, b) => b[1] - a[1]).slice(0, 2).map(([p]) => p.split('/').slice(-1)[0]);
    all.push(mk({ name: `co-use ${top.join('+') || 'members'} (${c.packages.slice(0, 2).map((d) => d.split('/').slice(-1)[0]).join(',')}${c.packages.length > 2 ? `+${c.packages.length - 2}` : ''})`, lang, packages: c.packages, owning: c.packages, arms: ['map'], signals: c.signals, caps: c.caps, words: c.words }));
  }

// S5 clones (top 12 per lang).
const clones = JSON.parse(readFileSync(`${D}/clones.json`, 'utf8'));
for (const lang of ['go', 'ts'] as const)
  for (const g of (clones[lang] as { a: string; b: string; unionLines: number; clones: number }[]).slice(0, 12)) {
    const sh = (d: string) => d.replace(A, '').replace('frontend/src/', '').replace('packages/', '');
    all.push(mk({ name: `clone ${sh(g.a)}<>${sh(g.b)}`, lang, packages: [g.a, g.b], owning: [g.a, g.b], arms: ['clone'], signals: [`s5 clone ${g.unionLines} lines in ${g.clones} clones`], caps: [], words: [] }));
  }

// Planner seeds (plan section 6); members confirmed with codegraph_explore on the chapter worktree.
const seed = (name: string, lang: Lang, owning: string[], calling: string[], syms: string[], escape?: string) =>
  all.push({ ...mk({ name, lang, packages: [...owning, ...calling], owning, arms: ['seed'], signals: [`seed ${name}`, ...syms.map((x) => `seed ref #${x}`)], caps: [], words: words(name) }), keep: true, escape });
seed('config-file-view-save', 'go', [`${A}internal/repocfg`, `${A}internal/apifiles`, `${A}internal/connfiles`, 'internal/scripts', 'internal/agentcfg'], ['internal/configfs'], ['FileView', 'SaveFile', 'FileDetail', 'Problem', 'LastGood']);
seed('config-file-view-save', 'ts', [`${FE}repo/state`, `${FE}studio/api/state`, `${FE}studio/state`], [`${FE}repo`, 'packages/workbench/src/config', 'packages/shared/domain'], ['ScriptFileView', 'FileDetail', 'RepoConfigFile', 'useSaveRepoConfigFile', 'useRepoConfigFile']);
seed('process-run-remaining', 'go', [`${A}internal/gitclient`, `${A}internal/githost/github`, 'internal/toolexec'], ['internal/procgroup'], ['Runner', 'Command', 'WaitDelay', 'Cancel'], 'process-run');
seed('config-editor-panes', 'ts', [`${FE}repo`, `${FE}ade/v2/settings`, `${FE}ade/v2/context`, `${FE}ade/v2/workflows`, `${FE}ade/v2/agents`], ['packages/workbench/src/config'], ['ConfigFileProblem', 'useConfigFormDraft', 'useAgentFileEditor', 'SaveConflictAlert']);
seed('settings-draft-diff-patch', 'ts', ['packages/git-ui/src/components/dialogs', 'packages/workbench/src/components'], [], ['patch', 'diffSection', 'draftBase']);

// Union by member-set Jaccard >= 0.5 per lang (unite of features.ts); hand-checked sets (x, seed) lead so their members survive.
const tier = (e: Entry) => (e.arms.includes('x') || e.arms.includes('seed') ? 0 : 1);
const merged: Entry[] = [];
const joins: string[] = [];
for (const f of [...all].sort((a, b) => tier(a) - tier(b) || b.rank - a.rank)) {
  const hit = merged.find((x) => x.lang === f.lang && jaccard(x.packages, f.packages) >= 0.5);
  if (!hit) { merged.push({ ...f, arms: [...f.arms] }); continue; }
  joins.push(`${f.lang} ${f.name} [${f.arms}] -> ${hit.name} [${hit.arms}] j=${jaccard(hit.packages, f.packages).toFixed(2)}`);
  hit.arms = [...new Set([...hit.arms, ...f.arms])];
  hit.signals = [...new Set([...hit.signals, ...f.signals])];
  hit.caps = [...new Set([...hit.caps, ...f.caps])];
  hit.words = [...new Set([...hit.words, ...f.words])];
  hit.keep = hit.keep || f.keep;
  if (f.arms.includes('seed') && !hit.name.includes(f.name)) hit.name = `${hit.name} / ${f.name}`;
  hit.escape = hit.escape ?? f.escape;
}

// Exclusions (2.1).
const excl = JSON.parse(readFileSync(`${D}/exclusions.json`, 'utf8')) as { id: string; name: string; status: string; modules: string[] }[];
const kept: Entry[] = [];
const dropped: string[] = [];
for (const e of merged) {
  const hitEx = e.keep ? undefined : excl.find((x) => e.packages.every((p) => x.modules.includes(p)) || (x.status === 'fixed' && jaccard(e.packages, x.modules) >= 0.5));
  if (hitEx) { dropped.push(`${e.lang} ${e.name} [${e.arms}] ${e.packages.length} members: ${hitEx.id} ${hitEx.name} (${hitEx.status})`); continue; }
  const g = guardOf(scan, e.packages, { caps: e.caps, words: e.words });
  const hand = e.arms.includes('x') || e.arms.includes('seed');
  if (g.guarded && !hand) { dropped.push(`${e.lang} ${e.name} [${e.arms}] ${e.packages.length} members: primitives row ${g.family} (guarded)`); continue; }
  // Escape: a primitives row fits the family and some member does not reach its seam.
  const memberCaps = e.packages.flatMap((d) => scan.modules.get(d)?.caps ?? []);
  if (hand) { kept.push(e); continue; }
  const hints = { caps: [...e.caps, ...memberCaps], words: e.words };
  for (const f of FAMILIES) {
    const seamed = f.lib?.go || f.lib?.ts || f.go?.notIn || f.ts?.notIn;
    if (!seamed) continue;
    const have = new Set(hints.words.map((w) => w.replace(/s$/, '')));
    const wordHit = f.id.split('-').every((w) => have.has(w.replace(/s$/, '')));
    if (!wordHit) continue;
    if (e.packages.some((m) => !reachesSeam(scan, m, f.id))) { e.escape = f.id; break; }
  }
  kept.push(e);
}

kept.sort((a, b) => b.rank - a.rank || b.arms.length - a.arms.length || (a.name < b.name ? -1 : 1));
kept.forEach((e, i) => { e.id = `F${String(i + 1).padStart(3, '0')}`; });
// Family schema of features.ts plus name, owning, escape, keep.
const out = kept.map((e) => ({ id: e.id, name: e.name, lang: e.lang, packages: e.packages, owning: e.owning, arms: e.arms, signals: e.signals, caps: e.caps, words: e.words, rank: e.rank, escape: e.escape ?? null }));
writeFileSync(OUT, `${JSON.stringify(out, null, 1)}\n`);
writeFileSync(`${D}/pool.json`, `${JSON.stringify({ missing: [...new Set(missing)], joins, dropped, pool: out.map((e) => ({ ...e, signals: undefined, caps: undefined, words: undefined, ownedLines: e.owning.reduce((s, d) => s + Math.min(RANK_CAP, linesOf(d)), 0) })) }, null, 1)}\n`);
console.log(JSON.stringify({ all: all.length, merged: merged.length, kept: kept.length, go: kept.filter((e) => e.lang === 'go').length, ts: kept.filter((e) => e.lang === 'ts').length, dropped: dropped.length, missing: [...new Set(missing)] }));
```

Source `p825/render-j.sh` (usage `render-j.sh F001`, writes `p825/dossiers/F001.md` and `p825/prompts/F001.rendered.md`, judge output `p825/units/J-F001.jsonl`):

```bash
#!/bin/bash
# usage: render-j.sh F001  -> p825/dossiers/F001.md, p825/prompts/F001.rendered.md (output p825/units/J-F001.jsonl)
F=$1; D=/tmp/kira-p825-map/p825; W=/home/user/kira-space/.claude/worktrees/v0330
mkdir -p $D/dossiers
(cd /tmp/kira-p825-map && P825_TREE=$W bun scripts/dedup/features.ts --dossier $F) > $D/dossiers/$F.md || exit 1
NAME=$(python3 -c "import json,sys;print(next(f['name'] for f in json.load(open('/tmp/kira-p825-map/scripts/dedup/testdata/features/families.json')) if f['id']=='$F'))")
sed -e "s#{{family}}#$F#g" -e "s#{{unit}}#J-$F#g" -e "s#{{name}}#($NAME)#g" -e "s#{{outPath}}#$D/units/J-$F.jsonl#g" -e "s#{{projectPath}}#$W#g" -e "s#{{cardsPath}}#$D/dossiers/$F.md#g" $D/prompts/judge.md > $D/prompts/$F.rendered.md
```

Source `p825/prompts/judge.md` (feature-judge.md patched: escape field, forbidden reads, name):

`````markdown
# Judge feature family {{family}} {{name}} ({{unit}})

Decide whether the members of one candidate family implement the same feature separately, and what
one shared module would remove. Model: opus. Read-only on source. Budget: aim for under 100 steps; stop reading once the verdict is clear.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{projectPath}}`. Standards: `{{projectPath}}/CLAUDE.md` and
  `{{projectPath}}/docs/ARCHITECTURE.md` (index) and the `docs/architecture/` files it names; read both before judging. Also read `{{projectPath}}/docs/architecture/primitives.md` (required).
- The dossier `{{cardsPath}}` holds the members: per module its doc, exports, capability imports,
  calls, the modules that call it, which guarded seams it calls, and the key units with
  `file:start-end` and sizes. The dossier is a lead, not proof: the family may be a false grouping.
- Forbidden reads (the orchestrator greps your log; a hit discards the unit): `plans/`, `docs/v0.3.30/`,
  anything under `/tmp/kira-p825-map` except `{{cardsPath}}` (other dossiers, `p825/units/`, `p825/prompts/`,
  `p825/cards.md`, `scripts/dedup/testdata/`, verdict files, earlier duplication findings or verdicts).
  Judge from the code in `{{projectPath}}` and the one dossier.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with `projectPath:
  {{projectPath}}` before any Read or Grep for a symbol, caller or call-graph question. Call it at
  least once per unit, again for the seam you propose and for every caller you list to migrate, to
  confirm location and blast radius. The orchestrator checks your log for these calls.
- Read member source for the spans that decide it. `Implemented` means the module owns the logic
  (lifecycle, state handling, algorithm), not that it calls a seam.

## Questions

1. Is the same functionality implemented in 2 or more members? Name the shared behaviour in one
   sentence and the members that implement it versus those that call a shared module already.
2. Which module is, or should be, the seam, and what must it offer (option, hook, split core)?
   Check an existing module before proposing a new one; extend or modularise when it covers part of
   the need.
3. Which callers migrate, as `file:line`?
4. `net`: lines removed minus lines added, from the members and the drafted seam API. No inflation;
   a second agent tries to break it. `risk`: low, med or high, with the reason in `reason`.
5. `bugRisk`: the concrete divergence or defect risk left if nothing changes, tied to a difference
   you saw between copies (one copy handles an edge case another misses), or "none seen".
6. `escape`: true when a member hand-rolls the functionality of a row of `docs/architecture/primitives.md`
   instead of calling that row's owner (a guard escape); name the row in `reason`. False otherwise.
7. `verdict`:
   - `feature-dup`: a maintainer would say these should be one module.
   - `partial`: a shared core is worth extracting, the rest stays.
   - `not-dup`: parallel by design (interface-parallel, per-package ownership), different work, or
     already unified.

## Output

`{{outPath}}`: exactly one JSON line, nothing else:

```json
{ "family": "{{family}}", "verdict": "feature-dup|partial|not-dup",
  "members": [{ "package": "<dir exactly as in the dossier>", "file": "path", "line": 1,
                "lines": 1, "callsSeam": false, "role": "owns|calls" }],
  "escape": false,
  "seam": { "module": "<dir>", "offer": "API and behaviour it must offer" },
  "migrate": ["file:line"], "net": 0, "risk": "low|med|high", "bugRisk": "…", "reason": "…" }
```

- `members` lists the dossier modules that matter, each with the span of its implementation (or of
  its call into the seam) and `callsSeam` true when it already uses the seam you propose.
- `escape` is a boolean. `feature-dup` and `partial` carry at least 2 members, `seam` and at least one `migrate` entry.
  `not-dup` carries `net` 0, `migrate` `[]`, `seam` null.
- `net` is an integer; `reason` states the evidence in 2 to 4 sentences.

Report in one line: verdict and net.
`````

Judge audit: `p825/audit.ts` branch for `J-F<nnn>` units, run by `p825/log.sh J-F<nnn> <agent>` (log.sh skips vocab for X and J units). Source of the branch:

```ts
if (unit.startsWith('J-')) {
  // Judge unit: one JSON line against the verdict schema of feature-judge.md (plus escape).
  const pool = JSON.parse(readFileSync('/tmp/kira-p825-map/scripts/dedup/testdata/features/families.json', 'utf8')) as { id: string }[];
  const dossier = readFileSync(`${D}/dossiers/${own}.md`, 'utf8');
  const heads = new Set([...dossier.matchAll(/^## (\S+) /gm)].map((m) => m[1]));
  const raw = readFileSync(`${D}/units/${unit}.jsonl`, 'utf8').split('\n').filter(Boolean);
  const problems: string[] = [];
  let o: any = null;
  if (raw.length !== 1) problems.push(`lines ${raw.length}, want 1`);
  try { o = JSON.parse(raw[0] ?? ''); } catch { problems.push('not json'); }
  if (o) {
    if (o.family !== own) problems.push(`family ${o.family}`);
    if (!['feature-dup', 'partial', 'not-dup'].includes(o.verdict)) problems.push(`verdict ${o.verdict}`);
    if (!Number.isInteger(o.net)) problems.push('net not integer');
    if (!['low', 'med', 'high'].includes(o.risk)) problems.push(`risk ${o.risk}`);
    if (typeof o.escape !== 'boolean') problems.push('escape not boolean');
    if (typeof o.bugRisk !== 'string' || typeof o.reason !== 'string') problems.push('bugRisk or reason missing');
    if (!Array.isArray(o.members)) problems.push('members missing');
    else for (const m of o.members) {
      if (!heads.has(m.package)) problems.push(`member ${m.package} not in dossier`);
      if (!m.file || !Number.isInteger(m.line) || !Number.isInteger(m.lines) || typeof m.callsSeam !== 'boolean' || !['owns', 'calls'].includes(m.role)) problems.push(`member fields ${m.package}`);
    }
    if (o.verdict === 'not-dup') {
      if (o.net !== 0 || (o.migrate ?? []).length !== 0 || o.seam !== null) problems.push('not-dup needs net 0, migrate [], seam null');
    } else {
      if ((o.members ?? []).length < 2) problems.push('fewer than 2 members');
      if (!o.seam?.module || !o.seam?.offer) problems.push('seam missing');
      if (!Array.isArray(o.migrate) || o.migrate.length < 1) problems.push('migrate empty');
    }
  }
  if (!pool.some((f) => f.id === own)) problems.push('family not in pool');
  console.log(JSON.stringify({ unit, agent, fresh: s.fresh, total: s.total, steps: s.steps, model: s.model, seconds: s.seconds, codegraph: cg.length, forbidden: bad.map(String), verdict: o?.verdict, net: o?.net, risk: o?.risk, escape: o?.escape, problems, overHardStop: s.fresh > 200000 }));
  process.exit(0);
}
const own = unit.startsWith('J-') ? unit.slice(2) : '';
const judgeForbidden = ['plans/', 'docs/v0\\.3\\.30', 'testdata/', 'verdicts', 'p825/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)', `p825/units/(?!J-${own}\\.jsonl)`, `dossiers/(?!${own}\\.md)`];
const bad = forbiddenIn(text, unit.startsWith('J-') ? judgeForbidden : ['plans/', 'docs/v0\\.3\\.30', 'testdata/', 'verdicts']);
```

Audit output fields for a judge: fresh, steps, codegraph (calls with projectPath v0330), forbidden (plans/, docs/v0.3.30, testdata/, verdicts, other p825 files, other units' output, other dossiers), verdict, net, risk, escape, problems (output parse against the verdict schema plus escape; empty means valid), overHardStop (fresh > 200,000).

## Unit J-F007

Audit: `{"unit":"J-F007","agent":"a82d5418c6df39e2d","fresh":140069,"total":1202372,"steps":14,"model":"claude-opus-5-5","seconds":69,"codegraph":4,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"partial","net":60,"risk":"med","escape":false,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F007.jsonl`):

```jsonl
{"family":"F007","verdict":"partial","members":[{"package":"internal/configfs","file":"internal/configfs/folder.go","line":97,"lines":55,"callsSeam":false,"role":"owns"},{"package":"internal/scripts","file":"internal/scripts/loader.go","line":266,"lines":44,"callsSeam":false,"role":"owns"},{"package":"internal/agentcfg","file":"internal/agentcfg/store.go","line":139,"lines":48,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/internal/repocfg","file":"apps/kira-space/internal/repocfg/service.go","line":149,"lines":36,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/internal/connfiles","file":"apps/kira-space/internal/connfiles/loader.go","line":387,"lines":29,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/internal/apifiles","file":"apps/kira-space/internal/apifiles/form.go","line":49,"lines":27,"callsSeam":false,"role":"owns"}],"escape":false,"seam":{"module":"internal/configfs","offer":"configfs.ViewProblem{Line,Message} plus ProblemView(*Problem) *ViewProblem; configfs.FileView{File,Path,Text,Hash,Problem,LastGood,Editable} embeddable in each module's JSON view; Folder[T].View(file) (FileView, bool) doing Get, LastGood = Problem!=nil && Value!=nil, Read with utf8.Valid check setting Editable=false on read error or bad UTF-8; and a Folder option (or SaveExpect) so baseHash \"\" means 'file must be absent', replacing agentcfg's hand-rolled TextHash conflict check. Module-specific locks, reloads, problem signatures, ids, secrets and repocfg's starter template stay in the modules."},"migrate":["internal/scripts/loader.go:266","internal/scripts/loader.go:284","internal/agentcfg/store.go:66","internal/agentcfg/store.go:139","internal/agentcfg/store.go:172","apps/kira-space/internal/repocfg/service.go:51","apps/kira-space/internal/repocfg/service.go:99","apps/kira-space/internal/repocfg/service.go:163","apps/kira-space/internal/connfiles/loader.go:197","apps/kira-space/internal/connfiles/loader.go:354","apps/kira-space/internal/connfiles/loader.go:388","apps/kira-space/internal/apifiles/store.go:305","apps/kira-space/internal/apifiles/store.go:381","apps/kira-space/internal/apifiles/form.go:12","apps/kira-space/internal/apifiles/form.go:49"],"net":60,"risk":"med","bugRisk":"apifiles.detailLocked (form.go:49-75) and connfiles.detail (loader.go:387-415) return string(src) with no utf8.Valid check (connfiles hardcodes Editable true, apifiles has no Editable), while scripts, agentcfg, repocfg and agentctx mark a non-UTF-8 file non-editable; a non-UTF-8 api or connection file loads into the YAML editor and a save writes back U+FFFD-replaced bytes. agentcfg.Save (store.go:172-186, same in agentctx) re-implements Folder.Save's baseHash conflict check outside the folder lock because Folder.Save skips the check for an empty baseHash.","reason":"Five members each rebuild the same config-file editor view from configfs.Folder: Get the entry, map Problem to an identical local {Line,Message} type (5 copies: repocfg ViewProblem, agentcfg ViewProblem, scripts FileViewProblem, apifiles/connfiles ProblemView+problemView), compute LastGood as Problem!=nil&&Value!=nil, then Folder.Read for text and hash with or without a UTF-8/Editable guard (scripts loader.go:284, agentcfg store.go:139, repocfg service.go:149, connfiles loader.go:387, apifiles form.go:49; agentctx store.go:78 is a sixth copy outside the family). Save paths only share the call to Folder.Save; their locking, reload and problem bookkeeping are module-specific, so only the view core and problem type move to configfs. Net counts roughly 125 lines removed (types, problemView helpers, view bodies, agentcfg hash check) against about 45 added in configfs, discounted because repocfg's Path field means repo path and cannot embed cleanly; risk is med since five bound JSON shapes and their frontend types move and apifiles gains an editable flag."}
```

## Unit J-F030

Audit: `{"unit":"J-F030","agent":"aad58aadd7ca7f8c8","fresh":56510,"total":733818,"steps":10,"model":"claude-opus-5-5","seconds":26,"codegraph":2,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"not-dup","net":0,"risk":"low","escape":false,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F030.jsonl`):

```jsonl
{"family":"F030","verdict":"not-dup","members":[{"package":"apps/kira-space/internal/adeflow","file":"apps/kira-space/internal/adeflow/rename.go","line":179,"lines":369,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/internal/configsync","file":"apps/kira-space/internal/configsync/apply.go","line":234,"lines":192,"callsSeam":false,"role":"owns"},{"package":"internal/configfs","file":"internal/configfs","line":1,"lines":0,"callsSeam":false,"role":"calls"}],"escape":false,"seam":null,"migrate":[],"net":0,"risk":"low","bugRisk":"none seen","reason":"The two journals run opposite protocols. adeflow/rename.go:179-547 is a roll-forward intent journal: one exclusive slot, write new file, retarget references, remove old only if its hash still matches, and RecoverRename finishes or drops. configsync/apply.go:234-425 is an undo journal with applying/committed states, backup copies, staged base.next swap, rollbackFiles restore and Recover at boot (docs/architecture/config-files.md:168 and ade.md:140 document each separately). The only shared mechanics are JSON marshal, WriteFile, ReadFile and Remove of one journal file, about 10 lines per copy. A generic journal seam would cost more API than it removes. internal/configfs has no journal code (0 grep hits) and appears only as a dependency, and no primitives.md row covers journaled writes, so nothing escapes a guard."}
```

## Unit J-F032

Audit: `{"unit":"J-F032","agent":"ad63483d9aa94c1fb","fresh":59146,"total":709810,"steps":9,"model":"claude-opus-5-5","seconds":48,"codegraph":2,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"partial","net":25,"risk":"med","escape":false,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F032.jsonl`):

```jsonl
{"family":"F032","verdict":"partial","members":[{"package":"apps/kira-space/internal/apivars","file":"apps/kira-space/internal/apivars/mask.go","line":21,"lines":27,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/internal/keptvars","file":"apps/kira-space/internal/keptvars/forms.go","line":72,"lines":48,"callsSeam":true,"role":"owns"},{"package":"internal/secrets","file":"internal/secrets/mask.go","line":17,"lines":32,"callsSeam":false,"role":"owns"}],"escape":false,"seam":{"module":"apps/kira-space/internal/keptvars","offer":"Keep Spellings(text) (raw, JSON-escaped, query/path/base64 from 8 bytes) as the one echo-spelling generator and add SortPairs(lists ...[]string) []string (longest-old-first stable merge of old/new pair lists, the body of agentapi.mergedReplacer); apivars.ReplacerPairs loops keptvars.Spellings(u.Rendered) and SortPairs instead of its own QueryEscape/PathEscape and per-secret sort; SecretPairs and agentapi.mergedReplacer call SortPairs. secrets.NewMasker stays: different output (bullet mask over plaintext, line split, no length floor, internal/secrets is a lower layer keptvars must not import since keptvars is stdlib-only)."},"migrate":["apps/kira-space/internal/apivars/mask.go:21","apps/kira-space/internal/agentapi/send.go:216","apps/kira-space/internal/agentapi/send.go:229","apps/kira-space/internal/keptvars/forms.go:102"],"net":25,"risk":"med","bugRisk":"apivars.ReplacerPairs emits only raw, QueryEscape and PathEscape forms, so bridge HTTP (http.go:79,154,182) and gRPC (grpc.go:423,442) masking misses JSON-escaped and base64 echoes of a substituted secret that agentapi masks for the same UsedSecret (send.go:214 secretSpellings exists only to patch that gap, its comment says so); a server echoing the secret JSON-escaped or base64 lands unmasked in response_history and op_log. apivars also sorts per secret by Rendered length, not per emitted pattern, unlike keptvars and mergedReplacer.","reason":"Three modules generate echo spellings of a secret and build longest-first strings.Replacer pairs: apivars (raw/query/path), keptvars.forms (raw/JSON/query/path/base64), secrets.NewMasker (raw/lines/JSON to a fixed mask); agentapi already stitches apivars and keptvars together via secretSpellings plus a third longest-first sort in mergedReplacer. Spelling generation and pair sorting are worth one owner (keptvars, which apivars can import without a cycle); NewMasker's plaintext-to-bullet masker with line splitting is a different job in a lower layer and stays. No primitives.md row covers secret masking, so no escape. Risk med: bridge masking widens to JSON/base64 forms, changing persisted history text and bridge mask tests."}
```

## Unit J-F017

Audit: `{"unit":"J-F017","agent":"a19ba48504cd098b4","fresh":69283,"total":873647,"steps":11,"model":"claude-opus-5-5","seconds":52,"codegraph":3,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"partial","net":60,"risk":"low","escape":false,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F017.jsonl`):

```jsonl
{"family":"F017","verdict":"partial","members":[{"package":"apps/kira-space/frontend/src/ade/v2/agents","file":"apps/kira-space/frontend/src/ade/v2/agents/useAgentFileEditor.ts","line":18,"lines":51,"callsSeam":true,"role":"owns"},{"package":"apps/kira-space/frontend/src/ade/v2/context","file":"apps/kira-space/frontend/src/ade/v2/context/AdeContextPane.vue","line":36,"lines":69,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/frontend/src/ade/v2/settings","file":"apps/kira-space/frontend/src/ade/v2/settings/AdeSettingsPane.vue","line":38,"lines":66,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/frontend/src/ade/v2/workflows","file":"apps/kira-space/frontend/src/ade/v2/workflows/AdeYamlPane.vue","line":40,"lines":10,"callsSeam":false,"role":"calls"},{"package":"apps/kira-space/frontend/src/repo","file":"apps/kira-space/frontend/src/repo/RepoFilePane.vue","line":41,"lines":16,"callsSeam":false,"role":"calls"},{"package":"packages/workbench/src/config","file":"packages/workbench/src/config/useConfigFormDraft.ts","line":34,"lines":143,"callsSeam":false,"role":"owns"}],"escape":false,"seam":{"module":"apps/kira-space/frontend/src/ade/v2/agents","offer":"AdeAgentFilePane.vue next to useAgentFileEditor: props query, save, testidPrefix, language, ariaLabel, noneHint, appliesHint, overSizeError; owns the useAgentFileEditor call, form.save shortcut and the shared template (none hint or ConfigFileProblem, lastGood hint, applies note with a default slot for extra notes such as keepsOnResume, read-only hint, CodeTextEditor, SaveBar with size/over status, SaveConflictAlert). Settings wraps it in its grid beside AdeSettingsSecrets/AdeSettingsResult (reading view from the same cached useAgentSettings query)."},"migrate":["apps/kira-space/frontend/src/ade/v2/context/AdeContextPane.vue:13","apps/kira-space/frontend/src/ade/v2/settings/AdeSettingsPane.vue:15"],"net":60,"risk":"low","bugRisk":"AdeSettingsPane is a copy of AdeContextPane: its header comment still says 'Markdown ... extra system prompt' while it edits YAML, and it reuses context i18n keys (space.ade.context.lastGood.hint, space.ade.context.size.status); both pass :can-save=\"dirty\" so an over-maxBytes draft still saves, and any fix (block save when over, new note) must be made twice or the panes drift.","reason":"The draft lifecycle is already unified: useGuardedDraft (U205/U206) under useConfigFormDraft, useAgentFileEditor and AdeYamlPane, plus SaveConflictAlert/ConfigFileProblem/SaveBar (U166/U207), so workflows, repo and workbench/config members only call seams and stay. What remains duplicated is the AdeContextPane and AdeSettingsPane template (lines 36-101 vs 38-101), near line-for-line identical apart from testids, language, i18n keys, the keepsOnResume note and the settings grid. One AdeAgentFilePane removes ~164 pane lines for ~92 new plus ~12 wrapper lines; no primitives.md row is hand-rolled (debounce via VueUse, dialogs via ConfigFileDialog)."}
```

## Unit J-F031

Audit: `{"unit":"J-F031","agent":"a1f236294481e040c","fresh":68487,"total":1157129,"steps":14,"model":"claude-opus-5-5","seconds":45,"codegraph":3,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"partial","net":25,"risk":"low","escape":false,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F031.jsonl`):

```jsonl
{"family":"F031","verdict":"partial","members":[{"package":"packages/workbench/src/components","file":"packages/workbench/src/components/SettingsShell.vue","line":46,"lines":22,"callsSeam":false,"role":"owns"},{"package":"packages/git-ui/src/components/dialogs","file":"packages/git-ui/src/components/dialogs/RepoSettingsDialog.vue","line":139,"lines":58,"callsSeam":false,"role":"owns"}],"escape":false,"seam":{"module":"packages/workbench/src/behaviour","offer":"New draftDiff.ts exporting valuesEqual(a,b) (array element-wise, object by JSON, primitive ===) and diffPatch<S>(base,current): Partial<S>|undefined walking Object.keys(base); SettingsShell keeps its section loop and calls diffPatch per section, RepoSettingsDialog calls it once on its flat snapshot for both isDirty and save (copying array leaves off the reactive draft). Dialog shell, draft lifecycle, validation and save flow stay per member."},"migrate":["packages/workbench/src/components/SettingsShell.vue:46","packages/workbench/src/components/SettingsShell.vue:57","packages/git-ui/src/components/dialogs/RepoSettingsDialog.vue:139","packages/git-ui/src/components/dialogs/RepoSettingsDialog.vue:164"],"net":25,"risk":"low","bugRisk":"RepoSettingsDialog's isDirty (139-145) walks every draft key generically, but save (164-194) hand-lists eight leaves; a new `source: 'repo'` leaf (its own header comment says it needs a 'patch-diff line') marks the dialog dirty yet Save closes without writing it, silently dropping the edit. Array compare also differs: join('\\n') there versus element-wise in SettingsShell.","reason":"Both members own the same draft-vs-baseline leaf diff that builds a Partial patch so unedited leaves never overwrite newer values: SettingsShell via generic valuesEqual/diffSection (SettingsShell.vue:46-67), RepoSettingsDialog via a generic isDirty plus eight hand-written per-key ifs (RepoSettingsDialog.vue:139-145, 164-194). git-ui already imports @workbench/behaviour, and useGuardedDraft is whole-value hash-guarded so it does not cover leaf diffing; only the diff core is worth sharing, the dialogs differ (sectioned shell with defaults/extra vs flat repo dialog). Net: about 58 lines removed (22 + 7 + 29) against about 33 added (24-line helper file, imports, 1-line isDirty, ~4-line save). No primitives.md row covers settings diff (the `diff` row is git diff/patch), so no escape."}
```

## Unit J-F024

Audit: `{"unit":"J-F024","agent":"a06af2017939d2804","fresh":67094,"total":752785,"steps":10,"model":"claude-opus-5-5","seconds":54,"codegraph":3,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"partial","net":-15,"risk":"low","escape":true,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F024.jsonl`):

```jsonl
{"family":"F024","verdict":"partial","members":[{"package":"apps/kira-space/internal/githost/github","file":"apps/kira-space/internal/githost/github/runner.go","line":97,"lines":39,"callsSeam":false,"role":"owns"},{"package":"internal/procgroup","file":"internal/procgroup/session.go","line":38,"lines":65,"callsSeam":true,"role":"owns"},{"package":"internal/toolexec","file":"internal/toolexec/exec.go","line":181,"lines":45,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/internal/gitclient","file":"apps/kira-space/internal/gitclient/runner.go","line":207,"lines":24,"callsSeam":false,"role":"owns"}],"escape":true,"seam":{"module":"internal/procgroup","offer":"Existing RunSession(ctx, argv, Opts{Env, Stdout, Stderr, Timeout, Grace, Kill}) returning Exit{Code, TimedOut, Cancelled, Incomplete}: own session, timeout, SIGTERM-then-SIGKILL group cancel, post-timeout/cancel group SIGKILL, WaitDelay handled as Incomplete. No API change needed for github: it passes its boundedWriters and maps TimedOut/Cancelled to context.DeadlineExceeded/ctx.Err() and Code to Result.ExitCode."},"migrate":["apps/kira-space/internal/githost/github/runner.go:97"],"net":-15,"risk":"low","bugRisk":"github execRunner.Run arms GracefulCancel then calls stopEscalate after cmd.Run with no follow-up group SIGKILL on timeout/cancel, unlike procgroup.RunSession (session.go:69-73) and toolexec.spawn (exec.go:210-212); a SIGTERM-ignoring gh child (credential helper, extension) outlives the 10s API timeout. It also turns exec.ErrWaitDelay (gh exited, a grandchild held stdout) into a hard error where RunSession reports Incomplete with the exit code.","reason":"github.execRunner.Run (runner.go:97-135) re-implements procgroup.RunSession's job: own timeout context, own process group, GracefulCancel, bounded writers, Wait and exit-code mapping, calling only the low-level GracefulCancel/Kill helpers instead of the 'Supervised process run' row's RunSession; azure already delegates to toolexec.RunIO. toolexec.spawn overlaps RunSession too, but it has no timeout (RunSession requires Timeout>0), an onStart/tail/overflow contract and 7+ callers, so it stays; gitclient's Start owns git-specific streaming Process (stdin pipes, Close, OnStderr tee, Setsid option) that RunSession cannot express, so it stays. Net: Run shrinks from 39 to about 24 lines (default timeout, RunSession call with the existing boundedWriters, Exit-to-Result/ctx-error mapping); Setpgid becomes Setsid, harmless for non-interactive gh with GH_PROMPT_DISABLED."}
```

## Unit J-F038

Audit: `{"unit":"J-F038","agent":"a60b969051f24a047","fresh":68578,"total":915683,"steps":12,"model":"claude-opus-5-5","seconds":39,"codegraph":3,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"not-dup","net":0,"risk":"low","escape":false,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F038.jsonl`):

```jsonl
{"family":"F038","verdict":"not-dup","members":[{"package":"apps/kira-space/internal/dbmcp","file":"apps/kira-space/internal/dbmcp/approval.go","line":337,"lines":364,"callsSeam":false,"role":"owns"},{"package":"internal/pairing","file":"internal/pairing/pairing.go","line":78,"lines":284,"callsSeam":false,"role":"owns"},{"package":"internal/approvals","file":"internal/approvals/queue.go","line":89,"lines":104,"callsSeam":false,"role":"calls"}],"escape":false,"seam":null,"migrate":[],"net":0,"risk":"low","bugRisk":"none seen: both brokers resolve via remove-under-lock-then-single-send on a buffered chan, so no double-send; expiry differs by design (dbmcp per-request timer plus ctx.Done, pairing RunExpiry ticker plus answer-time expired check plus Cancel on connection loss) and each covers its own abandon path.","reason":"The FIFO/byID data structure both brokers would share is already extracted: dbmcp.ApprovalBroker (approval.go:343) and pairing.Broker (pairing.go:84) both hold notify.PendingQueue, and internal/approvals is only the routing queue whose package doc says owners keep their answer semantics (dbmcp registers as an Owner, approval.go:370). What remains in each broker is owner logic with no overlap: pairing has per-client deny cooldown, sibling resolution per client, tokenauth mint with fail-closed deny, head-snapshot OrderedEmitter and direct prompt routing; dbmcp has held-result byte caps, typed SuppliedInputs with checkAnswer, ctx cancellation, origin-filtered abandon, audit observer and approvals.Queue item mirroring. The only common residue (park on chan, resolve-once, clear-and-abort, about 10-15 lines each) would need lock-held hooks for every owner side effect, so a generic core adds as much as it removes; no primitives.md row covers an approval broker, so no escape."}
```

## Unit J-F028

Audit: `{"unit":"J-F028","agent":"afd22f5a2269f6920","fresh":64463,"total":855428,"steps":10,"model":"claude-opus-5-5","seconds":42,"codegraph":3,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"partial","net":-5,"risk":"low","escape":false,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F028.jsonl`):

```jsonl
{"family":"F028","verdict":"partial","members":[{"package":"apps/kira-space/frontend/src/studio/state","file":"apps/kira-space/frontend/src/studio/state/guardedSavedWrite.ts","line":6,"lines":11,"callsSeam":true,"role":"owns"},{"package":"apps/kira-space/frontend/src/studio/views/shared","file":"apps/kira-space/frontend/src/studio/views/shared/immediateMutation.ts","line":36,"lines":8,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/frontend/src/studio/views/shared/keyvalue","file":"apps/kira-space/frontend/src/studio/views/shared/keyvalue/mutations.ts","line":39,"lines":5,"callsSeam":false,"role":"calls"}],"escape":false,"seam":{"module":"apps/kira-space/frontend/src/studio/state","offer":"guardedSavedWrite(write: (guarded: boolean) => Promise<T>, opts?: { when?: (err) => boolean; confirm?: (detail: string) => Promise<boolean> }): Promise<T | undefined>; defaults stay isChangedConflict and confirmOverwrite; send guarded, on a matching conflict ask, resend unguarded once, undefined on decline. Rename optional (guardedWrite) since callers are no longer saved-query only."},"migrate":["apps/kira-space/frontend/src/studio/views/shared/immediateMutation.ts:36","apps/kira-space/frontend/src/studio/views/grid/pendingChanges.ts:580"],"net":-5,"risk":"low","bugRisk":"none seen: all three copies use the same E_CONFLICT details.changed test, errorText detail and a single unguarded resend; only latent risk is a future fix (e.g. a second conflict on resend) landing in one copy.","reason":"The try-guarded / isChangedConflict / confirmOverwrite / resend-unguarded loop is written three times: guardedSavedWrite.ts:6-16 (generic core), immediateMutation.ts:36-43 (adds when/confirm overrides used by keyvalue ACL reset) and pendingChanges.ts:580-589 (grid commit, outside the family). keyvalue/mutations.ts only passes overwrite options to createImmediateMutator, so it is a caller, not a copy. Giving guardedSavedWrite optional when/confirm lets both other loops collapse to one call each (about -8 and +3 lines); the rest of createImmediateMutator (reload, sibling notify, failure aggregation) and commitPending (lock, reconcile, buildPlan) stays. No primitives.md row covers this, so no guard escape."}
```

## Unit J-F029

Audit: `{"unit":"J-F029","agent":"a6cd50a848eeebea8","fresh":54479,"total":822105,"steps":10,"model":"claude-opus-5-5","seconds":30,"codegraph":2,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"not-dup","net":0,"risk":"low","escape":false,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F029.jsonl`):

```jsonl
{"family":"F029","verdict":"not-dup","members":[{"package":"packages/workbench/src/behaviour","file":"packages/workbench/src/behaviour/guardedDraft.ts","line":57,"lines":114,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/frontend/src/ade/v2/agents","file":"apps/kira-space/frontend/src/ade/v2/agents/useAgentFileEditor.ts","line":25,"lines":9,"callsSeam":true,"role":"calls"},{"package":"packages/workbench/src/config","file":"packages/workbench/src/config/useConfigFormDraft.ts","line":97,"lines":21,"callsSeam":true,"role":"calls"},{"package":"apps/kira-space/frontend/src/views/repo","file":"apps/kira-space/frontend/src/views/repo/useFileEdit.ts","line":181,"lines":103,"callsSeam":false,"role":"owns"}],"escape":false,"seam":null,"migrate":[],"net":0,"risk":"low","bugRisk":"none seen: useFileEdit's own copy already handles the cases useGuardedDraft would miss for it (typing during the write via Monaco alternativeVersionId, BOM-preserving getValue, missing-file 'gone' conflict, on-focus disk recheck); both re-check dirtiness after the write and reset base hash on overwrite the same way.","reason":"useGuardedDraft (guardedDraft.ts:57-170) owns hash-guarded save; useAgentFileEditor (:25-33) and useConfigFormDraft (:97-117) already build on it, so 2 of 3 consumers are unified. Only useFileEdit (persist/overwrite/reload/checkDisk, useFileEdit.ts:181-283) keeps its own copy, and docs/architecture/ui-conventions.md:295 records it as 'Declined by design: useFileEdit (Monaco buffer, three-state conflict)'. Its draft is the Monaco model with version-id dirty tracking held in a per-tab Pinia store, plus gone/changed conflicts and a proactive disk recheck that the seam's ref-based draft and boolean conflict do not model. No primitives.md row covers draft save, so escape is false."}
```

## Unit J-F001

Audit: `{"unit":"J-F001","agent":"adec83610e4cb9355","fresh":82659,"total":893539,"steps":10,"model":"claude-opus-5-5","seconds":45,"codegraph":4,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"not-dup","net":0,"risk":"low","escape":false,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F001.jsonl`):

```jsonl
{"family":"F001","verdict":"not-dup","members":[{"package":"internal/configfs","file":"internal/configfs/edit.go","line":24,"lines":157,"callsSeam":false,"role":"owns"},{"package":"internal/agentport","file":"internal/agentport/yamledit.go","line":25,"lines":74,"callsSeam":false,"role":"calls"},{"package":"apps/kira-space/internal/proof","file":"apps/kira-space/internal/proof/inline.go","line":13,"lines":113,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/internal/adeflow","file":"apps/kira-space/internal/adeflow/writer.go","line":287,"lines":54,"callsSeam":false,"role":"calls"},{"package":"apps/kira-space/internal/apifiles","file":"apps/kira-space/internal/apifiles/lifecycle.go","line":38,"lines":7,"callsSeam":false,"role":"calls"},{"package":"apps/kira-space/internal/configsync","file":"apps/kira-space/internal/configsync/gate.go","line":91,"lines":33,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/internal/taskfiles","file":"apps/kira-space/internal/taskfiles/proofmd.go","line":372,"lines":37,"callsSeam":false,"role":"calls"},{"package":"apps/kira-space/internal/ade","file":"apps/kira-space/internal/ade/statefile.go","line":693,"lines":30,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/internal/repocfg","file":"apps/kira-space/internal/repocfg/store.go","line":245,"lines":15,"callsSeam":false,"role":"owns"}],"escape":false,"seam":null,"migrate":[],"net":0,"risk":"low","bugRisk":"Only overlap seen: proof/inline.go:25-125 InlineToJSON and configfs/yamlnode.go:77-147 walker.value/scalar apply the same anchor/alias/merge/non-string-key refusals, but diverge by design (proof errors on out-of-range ints, non-finite floats and duplicate keys and keeps key order and number text; configfs silently falls back to string and builds a map plus pointer index). A rule added to one (e.g. a new YAML tag) would not reach the other, but nothing wrong today.","reason":"Family is a co-use grouping on go.yaml.in/yaml/v3 plus configfs.EncodeYAML: the members already route YAML edits through the configfs yaml-edit seam (agentport apply calls MapIndex/SetKey/EncodeYAML; adeflow setScalar/dropKeys call MapIndex/RemoveKey; apifiles uses ParseMapping/SetKey/ValueNode/EncodeYAML) and their remaining node code is per-domain (adeflow style-preserving scalar kinds, agentport list-append and fresh-file key order with comments-only/empty-file tolerance ParseMapping rejects, configsync credential scan, repocfg key locator, ade struct marshal). The one parallel walk (proof InlineToJSON vs configfs walker.value) has different outputs (ordered raw JSON vs map + JSON-pointer index) and error models, so a shared visitor would cost about as many lines as it removes. No primitives.md row is hand-rolled: yaml-edit and config-edit are called, not reimplemented."}
```

## Unit J-F023

Audit: `{"unit":"J-F023","agent":"a5655c4bf7de66a30","fresh":64705,"total":640078,"steps":9,"model":"claude-opus-5-5","seconds":41,"codegraph":3,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"not-dup","net":0,"risk":"low","escape":false,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F023.jsonl`):

```jsonl
{"family":"F023","verdict":"not-dup","members":[{"package":"apps/kira-space/frontend/src/studio/state","file":"apps/kira-space/frontend/src/studio/state/connectionConfig.ts","line":29,"lines":36,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/frontend/src/studio/api/state","file":"apps/kira-space/frontend/src/studio/api/state/apiFileQueries.ts","line":12,"lines":36,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/frontend/src/repo/state","file":"apps/kira-space/frontend/src/repo/state/repoConfigQueries.ts","line":16,"lines":13,"callsSeam":false,"role":"owns"},{"package":"apps/kira-space/frontend/src/repo","file":"apps/kira-space/frontend/src/repo/RepoFilePane.vue","line":41,"lines":16,"callsSeam":true,"role":"calls"},{"package":"packages/workbench/src/config","file":"packages/workbench/src/config/ConfigFileDialog.vue","line":1,"lines":200,"callsSeam":true,"role":"owns"}],"escape":false,"seam":null,"migrate":[],"net":0,"risk":"low","bugRisk":"none seen: copies differ only by intended cache policy (api invalidates view key exact, connection the view prefix, repo the whole repoConfig tree with no setQueryData since its args carry path+file), not by a missed edge case.","reason":"The feature (load, form/YAML draft, hash-guarded save, conflict reload) is already unified in packages/workbench/src/config: ConnectionFileDialog.vue:78, ApiVariablesDialog.vue:26, RepoFilePane.vue:41 and RunFileDialog.vue:74 all call useConfigFormDraft, and the dialogs share ConfigFileDialog. What remains per member is a 3-hook TanStack binding (file query, save mutation, stateless form mutation) to each domain's bridge call; connection and api are textually parallel, but repo uses {path,file} args and run resolves its seam via useAutomationsModule inside setup, so a factory would fit only 2 members and save about 54 lines against about 40 added (net ~14). That is interface-parallel per-domain server-state wiring through the TanStack primitive, not a hand-rolled duplicate; no primitives.md row is escaped."}
```

## Unit J-F004

Audit: `{"unit":"J-F004","agent":"a5d7bfba7bb149e62","fresh":67316,"total":757982,"steps":10,"model":"claude-opus-5-5","seconds":50,"codegraph":2,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|skip|vocab|groups)/"],"verdict":"partial","net":20,"risk":"med","escape":false,"problems":[],"overHardStop":false}`

Output (`p825/units/J-F004.jsonl`):

```jsonl
{"family":"F004","verdict":"partial","members":[{"package":"apps/kira-space/frontend/src/studio/views/console","file":"apps/kira-space/frontend/src/studio/views/console/ConsoleSlickGrid.vue","line":565,"lines":134,"callsSeam":true,"role":"owns"},{"package":"apps/kira-space/frontend/src/studio/views/grid","file":"apps/kira-space/frontend/src/studio/views/grid/SlickGridHost.vue","line":1490,"lines":176,"callsSeam":true,"role":"owns"},{"package":"apps/kira-space/frontend/src/studio/views/shared/slick","file":"apps/kira-space/frontend/src/studio/views/shared/slick/gridHostShared.ts","line":1,"lines":123,"callsSeam":true,"role":"owns"}],"escape":false,"seam":{"module":"apps/kira-space/frontend/src/studio/views/shared/slick","offer":"Extend gridHostShared.ts with `baseKiraGridOptions(rowHeight, dataSource, overrides)` (the ~15 options both hosts set identically: enableColumnReorder/enableHtmlRendering false, LegacyOff autosize, scrollRenderThrottling 10, mouse-wheel handler off, cell navigation, no add row, autoEdit/asyncEditorLoading/editorCellNavOnLRKeys false, autoCommitEdit, kira-cell-selected, multiSelect, dataItemColumnValueExtractor) and `teardownKiraGrid({grid, eventHandler, selectionModel, resizeObserver})` doing the shared hand-ordered disconnect/unsubscribeAll/selectionModel.destroy/grid.destroy(true); hosts keep their own subscriptions, sort, editing and view-state code."},"migrate":["apps/kira-space/frontend/src/studio/views/console/ConsoleSlickGrid.vue:582","apps/kira-space/frontend/src/studio/views/console/ConsoleSlickGrid.vue:682","apps/kira-space/frontend/src/studio/views/grid/SlickGridHost.vue:1520","apps/kira-space/frontend/src/studio/views/grid/SlickGridHost.vue:1638"],"net":20,"risk":"med","bugRisk":"Copies already drift: SlickGridHost seeds scrollVelocityTracker after restoring scrollTop, with a comment that seeding earlier breaks the first gesture's velocity; ConsoleSlickGrid seeds at mount (line ~631) then restores scroll later in restoreViewState, so a restored console tab feeds the tracker a spurious jump. Option sets also diverge silently (console omits forceSyncScrolling, uses explicitInitialization false), so a future slickgrid-option fix applied to one host can miss the other.","reason":"F004 groups modules only because they import slickgrid. git-ui components/graph/lib (CommitGrid on raw SlickGrid with commit-graph geometry) and grid/slick (editor, row values) do different work in other packages and are not duplicates. The two KiraSlickGrid hosts already share data source, selection model, scroll probes, gutter, row band and row-height via shared/slick/gridHostShared.ts, but each still hand-writes the same constructor option block and mount/teardown sequence (ConsoleSlickGrid.vue:565-698, SlickGridHost.vue:1490-1665), so a small shared core is worth adding to the existing seam. Raw ResizeObserver and scroll addEventListener in both hosts carry a documented decline (hand-ordered teardown versus SlickGrid's scroll listener), so no primitives-row escape is claimed."}
```

## Test clone setup (step 6, first half)

- `p825/test-clones.ts`: jscpd with ratchet flags over the `ts.test` scope. 869 files, 1,261 clone pairs, baseline union 19,662 lines (matches ratchet). 601 clusters by (dir A, dir B, normalised first clone line); top 30 written to `p825/test-clones.json`, union 7,371 lines.
- Kinds: 24 ui (T01-T24: `tests/ui`, `visual`, `mobile`, `screenshots`, `.shot.ts`, workbench `testing/ui`), 6 unit (U01-U06: `tests/ipc`, git-ui state). Top: T01 1,092, T02 691, T03 656, T04 540, T05 433, T06 414, U01 292.
- Prompts `p825/prompts/T-ui.md`, `T-unit.md` rendered by `p825/render-t.sh` from `prompts/test.md` (clusters and spans inline, 200,000 fresh hard stop). Output `p825/units/T-<kind>.jsonl`.
- `p825/audit.ts T-ui|T-unit <agent>`: parse, per-cluster fields, every cluster id exactly once, codegraph calls, forbidden reads, fresh tokens.
- No agent spawned, no spend. Resume: rerun `bun p825/test-clones.ts` (same HEAD, same result), then `render-t.sh`.

## Unit T-ui

Audit: `{"unit":"T-ui","agent":"a49701a15ac7ca134","fresh":200121,"total":8908583,"steps":57,"model":"claude-opus-5-5","seconds":358,"codegraph":4,"forbidden":["/verdicts/","/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|vocab|groups|test-clones)/"],"clusters":24,"lines":24,"extract":13,"net":2408,"problems":["T06 files","T07 files","T08 files","T12 files","T17 files","T18 files","T19 files","T20 files","T22 files","T23 files","T24 files"],"overHardStop":true}`

Output (`p825/units/T-ui.jsonl`):

```jsonl
{"cluster": "T01", "files": ["apps/kira-space/tests/ui/studio/slick-grid.spec.ts", "apps/kira-space/tests/ui/studio/perf.spec.ts", "apps/kira-space/tests/ui/studio/scroll-trace.spec.ts", "apps/kira-space/tests/ui/studio/row-coloring.spec.ts", "apps/kira-space/tests/ui/studio/budgets.spec.ts", "apps/kira-space/tests/ui/studio/control-sizing.spec.ts", "apps/kira-space/tests/ui/studio/mode-switch.spec.ts", "apps/kira-space/tests/ui/studio/document-view-readonly.spec.ts", "apps/kira-space/tests/ui/studio/document-new-save-double-submit.spec.ts", "apps/kira-space/tests/ui/studio/document-edit.spec.ts", "apps/kira-space/tests/ui/studio/immediate-write-connection-drop.spec.ts", "apps/kira-space/tests/ui/studio/font-roles.spec.ts"], "unionLines": 1092, "helper": {"path": "apps/kira-space/tests/ui/studio/support/connectionArgs.ts", "api": "existing postgresCreateArgs(name) / mongoCreateArgs(name) (newConnectionArgs(name, kind) from support/connect.ts): the connections.create args the dialog really sends; replaces each hand-written 17-line `args: { name, kind, color, mode, ..., throttlePerSec: 0 }` literal with one line"}, "net": 380, "risk": "low", "verdict": "extract", "reason": "About 24 connectionsCreate snapshots (11 in slick-grid, 1 each in 13 other specs, incl. ui/resize-handle-color) spell out a stale args literal (host 127.0.0.1, no mcp* fields) that no longer matches what the dialog sends; it only works because mockRuntime.findSnap answers a channel with a single snapshot regardless of args. Swapping each literal for the existing postgresCreateArgs/mongoCreateArgs call (already used by sql-schema, autocomplete, console-format) removes ~16 lines per site, ~24x16=384, no helper code added. Other T01 members (http responses, data-view pages, interaction reads) are counted under T03, T09, T10."}
{"cluster": "T02", "files": ["apps/kira-space/tests/ui/studio/mask-preview.spec.ts", "apps/kira-space/tests/ui/studio/http-curl.spec.ts"], "unionLines": 691, "helper": {"path": "apps/kira-space/tests/ui/studio/support/postgresFixture.ts", "api": "existing connectAndExpandControl(connectionId) and engineFixture readSnapshot(connectionId, path, page): replace the inline connectionsConnect + 3 treeChildren snapshots and the inline DATA_OP.read snapshot; plus a file-local secretCurlControl(revealResponse) in http-curl.spec.ts building its collectionsList/variablesListEnvironments/variablesList/variablesReveal CONTROL"}, "net": 85, "risk": "low", "verdict": "extract", "reason": "Most T02 spans are 6-10 line test headers whose relaunch setups already go through per-spec helpers and differ per test (keep). The real duplication is mask-preview.spec.ts: both tests inline the 29-line connect+tree block that connectAndExpandControl returns verbatim and a 13-line read snapshot readSnapshot builds (~80 lines), and http-curl.spec.ts repeats a 14-line secret CONTROL differing only in the reveal response (~12 net). Connect UI sequences in these spans are counted under T15."}
{"cluster": "T03", "files": ["apps/kira-space/tests/ui/studio/http-history.spec.ts", "apps/kira-space/tests/ui/studio/http-request.spec.ts", "apps/kira-space/tests/ui/studio/api-ui-consistency.spec.ts", "apps/kira-space/tests/ui/studio/http-raw.spec.ts", "apps/kira-space/tests/ui/studio/http-variables.spec.ts", "apps/kira-space/tests/ui/studio/http-dynamic-values.spec.ts", "apps/kira-space/tests/ui/studio/http-request-body.spec.ts", "apps/kira-space/tests/ui/studio/module-state.spec.ts"], "unionLines": 656, "helper": {"path": "apps/kira-space/tests/ui/studio/support/apiMode.ts", "api": "existing httpResponse(overrides?: Record<string, unknown>, base?): full HttpResponse object with defaults (200 OK, utf8, empty headers/body); call sites pass only body/bodyBytes/finalUrl/elapsedMs that differ"}, "net": 150, "risk": "low", "verdict": "extract", "reason": "T03 overlaps T01 on the connectionsCreate args literals (counted there); its residual is the hand-written 13-line HTTP response literal (status, statusText, proto, headers, body, bodyEncoding, bodyBytes, bodyTruncated, elapsedMs, finalUrl, redirects), found 22 times across 8 specs while apiMode.httpResponse already builds it and http-pipes/http-raw use it. Each site shrinks to 1-3 lines (~7-10 saved), ~150 net conservatively. interaction.spec rows in T03 are counted in T09; sql-schema/grpc spans are per-test data already on helpers."}
{"cluster": "T04", "files": ["apps/kira-space/tests/ui/studio/autocomplete.spec.ts", "apps/kira-space/tests/ui/studio/sql-schema.spec.ts", "apps/kira-space/tests/ui/studio/console-explain.spec.ts", "apps/kira-space/tests/ui/studio/console-format.spec.ts", "apps/kira-space/tests/ui/studio/console.spec.ts", "apps/kira-space/tests/ui/studio/console-large-result.spec.ts", "apps/kira-space/tests/ui/studio/definition.spec.ts", "apps/kira-space/tests/ui/studio/cell-editor.spec.ts", "apps/kira-space/tests/ui/studio/tree.spec.ts", "apps/kira-space/tests/ui/studio/tab-filter-state.spec.ts", "apps/kira-space/tests/ui/studio/grid-copy-menu.spec.ts", "apps/kira-space/tests/ui/studio/console-script.spec.ts"], "unionLines": 540, "helper": {"path": "apps/kira-space/tests/ui/studio/support/connectionArgs.ts", "api": "new export newConnectionControl(args: Record<string, unknown>, summary: ConnectionSummary): ControlSnapshot[] returning [{ channel: IPC.connectionsList, response: [] }, { channel: IPC.connectionsCreate, args, response: summary }]; call site: ...newConnectionControl(mariadbCreateArgs('MariaDB'), CONNECTION_SUMMARY)"}, "net": 520, "risk": "low", "verdict": "extract", "reason": "The per-test prologue in T04 is an empty connectionsList snapshot followed by a 5-line connectionsCreate snapshot whose args already come from a *CreateArgs helper; rg over tests/ui and tests/ipc finds this exact 6-line shape 110 times in 46 files (autocomplete 15, sql-schema 12, console-explain 11, console-format 10, console 9). One spread line per site saves 5 lines each (550) minus ~12 helper lines. Per-test CONNECTION_ID/FIXTURE consts stay, since ids differ by design; the connect UI calls already use connectMariadb/connectMongo."}
{"cluster": "T05", "files": ["apps/kira-space/tests/ui/studio/credential-reveal.spec.ts", "apps/kira-space/tests/ui/studio/secrets.spec.ts", "apps/kira-space/tests/ui/studio/connection-paste-credentials.spec.ts", "apps/kira-space/tests/ui/studio/datagrip-import.spec.ts", "apps/kira-space/tests/ui/studio/preconnect.spec.ts", "apps/kira-space/tests/ui/studio/dbmcp-review-connection.spec.ts", "apps/kira-space/tests/ui/studio/dbmcp-unreachable.spec.ts", "apps/kira-space/tests/ui/color-rails.spec.ts"], "unionLines": 433, "helper": {"path": "apps/kira-space/tests/ui/studio/support/engineFixture.ts", "api": "existing connectionSummary(kind, port, database, username, id, name, color): ConnectionSummary with every default field; call sites spread it and override only differing fields, e.g. { ...connectionSummary('postgres', 5432, 'testdb', 'testuser', 'pg-1', 'Pg', 'none'), preconnect: {...} }"}, "net": 190, "risk": "low", "verdict": "extract", "reason": "Eight specs hand-write a ~33-line ConnectionSummary literal (mcp*, maskReviewOn, sortOrder, createdAt ... identical to engineFixture.connectionSummary, grep mcpStatementTimeoutSec: 10 in specs = 8). Each becomes 2-6 lines, ~8x25=200 saved, no helper added. ScriptRun/ui-leftovers spans in T05 are small per-spec records (keep); slick-grid spans are T01 args."}
{"cluster": "T06", "files": [], "unionLines": 414, "helper": null, "net": 0, "risk": "low", "verdict": "keep", "reason": "ADE specs already route setup through per-spec openers (openPage, openPlan, openWorkflows) and the spans are 5-10 line test headers whose control lists differ per test. The one real copy, automations-mcp.spec.ts 235-256 vs 265-286 (script/run contract setup), saves ~18 lines with a local builder, under the 20-line bar."}
{"cluster": "T07", "files": [], "unionLines": 286, "helper": null, "net": 0, "risk": "low", "verdict": "keep", "reason": "Spans are import blocks; each spec imports the subset it uses. A barrel re-export would hide where helpers live and save no real code."}
{"cluster": "T08", "files": [], "unionLines": 268, "helper": null, "net": 0, "risk": "low", "verdict": "keep", "reason": "sql-schema, module-state and data-view-column-search spans are the connectionsList+connectionsCreate prologue counted under T04. The residue is a 4-6 line per-test CONTROL of tabsList(httpRequestTab/grpcTab) + p15bVariableControl() + relaunch, already on helpers and differing per test."}
{"cluster": "T09", "files": ["apps/kira-space/tests/ui/studio/interaction.spec.ts"], "unionLines": 268, "helper": {"path": "apps/kira-space/tests/ui/studio/interaction.spec.ts", "api": "file-local ORDERS_COLUMNS, CUSTOMERS_COLUMNS, EMPLOYEES_COLUMNS, PRODUCTS_COLUMNS ColumnDescriptor[] consts plus readSnap(payload, columns, rows, pageSize = 100): PortSnapshot that wraps engineFixture.orderItemsPage(columns, rows, pageSize) in { op: DATA_OP.read, payload, response: { kind: 'read', page, source: 'server' } }"}, "net": 300, "risk": "low", "verdict": "extract", "reason": "interaction.spec.ts PORT (lines 293-1010, ~717 lines) holds 16 read snapshots, each re-spelling 2-4 seven-line column descriptors (42 descriptors total, for 4-5 tables) and an 8-line keyset position block. Per-table column consts plus one builder over the existing orderItemsPage shrink each read from ~45 to ~4 lines; estimated ~420 saved minus ~110 for consts and builder, reported conservatively as 300. Rows and filters stay at the call site, so each read stays readable. Covers T17 and T20 lines in this file."}
{"cluster": "T10", "files": ["apps/kira-space/tests/ui/studio/data-view.spec.ts"], "unionLines": 219, "helper": {"path": "apps/kira-space/tests/ui/studio/support/postgresFixture.ts", "api": "existing BIG_ROWS_COLUMNS (id integer PK, hash text) and bigRowsRows(count, startId) (md5 hash rows); data-view pages become { kind: 'tabular', columns: BIG_ROWS_COLUMNS, rows: bigRowsRows(10, 1), position: {...}, truncatedCells: 0 }"}, "net": 170, "risk": "low", "verdict": "extract", "reason": "data-view.spec.ts declares about 12 LogicalPage consts (PAGE_B ... PAGE_S) that each repeat the 16-line id/hash column pair BIG_ROWS_COLUMNS already exports, and list md5(id) rows that bigRowsRows generates (PAGE_F rows are md5 of 1..10). Reusing both removes ~16 column lines per page plus most literal row lines; ~170 net, position blocks kept inline since they differ per page and drive the test."}
{"cluster": "T11", "files": ["apps/kira-space/tests/ui/studio/api-ui-consistency.spec.ts", "apps/kira-space/tests/ui/studio/grpc-request.spec.ts", "apps/kira-space/tests/ui/studio/api-cross-window-sync.spec.ts", "apps/kira-space/tests/ui/studio/api-secret-reveal-isolation.spec.ts", "apps/kira-space/tests/ui/studio/api-lifecycle.spec.ts", "apps/kira-space/tests/ui/studio/collections.spec.ts", "apps/kira-space/tests/ui/studio/api-request-conflict.spec.ts", "apps/kira-space/tests/ui/studio/api-tab-close.spec.ts", "apps/kira-space/tests/ui/studio/api-variables-matrix.spec.ts", "apps/kira-space/tests/ui/studio/http-variables.spec.ts"], "unionLines": 209, "helper": {"path": "apps/kira-space/tests/ui/studio/support/apiMode.ts", "api": "new export savedHttpRequest(overrides?: Partial<Record<string, unknown>>) returning the saved request default { method: 'GET', url, headers: [], bodyMode: 'none', body: '', code: '', codeLanguage: 'json', urlEncoded: [], formData: [], binaryFile: null } merged with overrides; plus export UNARY_SCHEMA moved from grpc-request.spec.ts"}, "net": 80, "risk": "low", "verdict": "extract", "reason": "The 11-line saved HTTP request literal (binaryFile: null) appears 11 times in 9 api specs; a builder brings each to 1-2 lines (~9 saved each, ~100) minus ~15 helper lines. UNARY_SCHEMA (22 lines) is defined identically in api-ui-consistency.spec.ts and grpc-request.spec.ts. The collection tree literals themselves vary per test (ids, names) and stay inline."}
{"cluster": "T12", "files": [], "unionLines": 207, "helper": null, "net": 0, "risk": "low", "verdict": "keep", "reason": "Mixed shapes: collection item lists (per-test ids, counted with T11 builders), and sql-schema/data-view-column-search/budgets spans that are the connection prologue counted under T04/T01. No single further helper removes 20 lines."}
{"cluster": "T13", "files": ["apps/kira-space/tests/ui/studio/copy-coverage-docker-automations.spec.ts", "apps/kira-space/tests/ui/studio/copy-wording-docker-automations.spec.ts", "apps/kira-space/tests/ui/studio/consistency-docker-automations.spec.ts", "apps/kira-space/tests/ui/studio/ui-leftovers-docker-automations.spec.ts"], "unionLines": 188, "helper": {"path": "apps/kira-space/tests/ui/studio/support/dockerFixture.ts", "api": "existing BRIDGE_PKG, OK_STATUS and setupDocker(relaunch, { handlers }) imported instead of local copies; new export customScript(overrides) in the same module (or a new support/automationsFixture.ts) building the CustomScript record (id, name, command, workingDir, dirMode, color, ...) shared by the three automations copy specs"}, "net": 90, "risk": "med", "verdict": "extract", "reason": "Four *-docker-automations specs redefine BRIDGE_PKG and a ~26-line OK_STATUS that dockerFixture.ts already exports, plus local setupDocker variants (~25 lines) differing only in handlers the shared one accepts. The 25-line SCRIPT record repeats in three files with 3-5 differing fields. The test bodies in T13 spans assert different things (catalog text vs exact wording) and stay. Med risk: the local setupDocker serves empty Images/Volumes, so handlers must be passed explicitly."}
{"cluster": "T14", "files": ["apps/kira-space/tests/ui/studio/slick-grid.spec.ts", "apps/kira-space/tests/ui/studio/perf.spec.ts", "apps/kira-space/tests/ui/studio/scroll-trace.spec.ts", "apps/kira-space/tests/ui/studio/row-coloring.spec.ts", "apps/kira-space/tests/ui/studio/budgets.spec.ts", "apps/kira-space/tests/ui/resize-handle-color.spec.ts", "apps/kira-space/tests/ui/studio/view-head-band.spec.ts", "apps/kira-space/tests/ui/studio/tabs.spec.ts"], "unionLines": 166, "helper": {"path": "apps/kira-space/tests/ui/studio/support/connect.ts", "api": "existing connectAndExpand(page, name, color): createConnection(postgres) + connect via row menu + wait for connected + expand root, DB_PATH, APP_PATH"}, "net": 200, "risk": "low", "verdict": "extract", "reason": "rg finds 26 inline copies of createConnection(page, 'postgres', name) followed by connRow/openRowMenu/menu-item-connect/status-dot wait and the three expandRow calls; that is connectAndExpand verbatim (32 studio specs already call it). Each ~10-line copy becomes one call, ~9 lines x 26 = 234, reported 200 since a few sites stop before APP_PATH. tests/ui root specs already import from ./studio/support (23 do)."}
{"cluster": "T15", "files": ["apps/kira-space/tests/ui/studio/cell-editor.spec.ts", "apps/kira-space/tests/ui/studio/document-edit.spec.ts", "apps/kira-space/tests/ui/studio/document-view-readonly.spec.ts", "apps/kira-space/tests/ui/studio/document-new-save-double-submit.spec.ts", "apps/kira-space/tests/ui/studio/grid-keyboard-edit.spec.ts", "apps/kira-space/tests/ui/studio/grid-clipboard-roundtrip.spec.ts", "apps/kira-space/tests/ui/studio/grid-staged-close.spec.ts", "apps/kira-space/tests/ui/studio/mask-preview.spec.ts", "apps/kira-space/tests/ui/studio/stream-produce.spec.ts", "apps/kira-space/tests/ui/studio/stream-copy.spec.ts", "apps/kira-space/tests/ui/studio/tab-switch-retention.spec.ts", "apps/kira-space/tests/ui/studio/console-script.spec.ts"], "unionLines": 165, "helper": {"path": "apps/kira-space/tests/ui/studio/support/connect.ts", "api": "new export connectFirst(page: Page): Promise<void> = openRowMenu(page, '') + click menu-item-connect + expect connectionRow status-dot data-status connected (10 s); connectAndExpand, connectRedis and connectMongo call it instead of their own copies"}, "net": 160, "risk": "low", "verdict": "extract", "reason": "66 inline connect sequences sit in 42 spec files; after T14 takes the 26 postgres create+connect+expand copies, ~40 remain (pre-listed connections, mongo, sqlite, kafka, sqs, local connect() helpers) that repeat the same 5-line connect-and-wait block. One call per site saves ~4-5 lines (~180) and the three copies inside connect.ts collapse too, minus ~10 helper lines. settings-apply-on-save and http-dynamic-values spans in T15 are unrelated short clicks and stay."}
{"cluster": "T16", "files": ["apps/kira-space/tests/ui/studio/console.spec.ts", "apps/kira-space/tests/ui/studio/console-format.spec.ts", "apps/kira-space/tests/ui/studio/console-explain.spec.ts", "apps/kira-space/tests/ui/studio/console-copy-all.spec.ts", "apps/kira-space/tests/ui/studio/console-large-result.spec.ts", "apps/kira-space/tests/ui/studio/console-script.spec.ts", "apps/kira-space/tests/ui/studio/sql-schema.spec.ts"], "unionLines": 154, "helper": {"path": "apps/kira-space/tests/ui/studio/support/connect.ts", "api": "new export openConsoleView(page: Page, path: string): Promise<Locator> = openConsoleFromMenu(page, path), then expect console-view visible, returns the console-view locator"}, "net": 55, "risk": "low", "verdict": "extract", "reason": "rg finds 31 copies in 7 specs of openConsoleFromMenu(...) followed by const view = page.locator(console-view) and await expect(view).toBeVisible(); one call saves 2 lines each (62) minus ~7 helper lines. The visibility check is a readiness wait, not what these specs assert. The connect lines in T16 spans are counted under T14/T15."}
{"cluster": "T17", "files": [], "unionLines": 153, "helper": null, "net": 0, "risk": "low", "verdict": "keep", "reason": "All spans sit in interaction.spec.ts PORT read snapshots; the extraction and its lines are counted once under T09."}
{"cluster": "T18", "files": [], "unionLines": 147, "helper": null, "net": 0, "risk": "low", "verdict": "keep", "reason": "ADE/automations test headers calling per-spec openers (openWorkflows, openPlan) followed by distinct clicks; already on helpers. The largest residue, repo-workspace.spec.ts 331-346 vs 433-448, is a 16-line restoredRepoTabs control differing in the blame stream, below the 20-line bar alone."}
{"cluster": "T19", "files": [], "unionLines": 146, "helper": null, "net": 0, "risk": "low", "verdict": "keep", "reason": "Short per-file setups (openPlan/openDetails, update-dialog updateStatus response) already on per-spec helpers; each file-local pair saves 5-12 lines, so no single helper reaches 20 net."}
{"cluster": "T20", "files": [], "unionLines": 142, "helper": null, "net": 0, "risk": "low", "verdict": "keep", "reason": "interaction.spec.ts spans are counted under T09; the grid-stale-row and mutations spans are single 15-line page literals with their own rows, too small to extract."}
{"cluster": "T21", "files": ["apps/kira-space/tests/ui/copy-icon-button.spec.ts", "apps/kira-space/tests/ui/settings-ops-merged.spec.ts"], "unionLines": 135, "helper": {"path": "apps/kira-space/tests/ui/support/dbOps.ts", "api": "existing gitOp(record): op-log record with Space git defaults (category git, module git, trigger user, source Kira Space, repoRoot /work/alpha, steps [], ...); call sites pass id, startedAt, durationMs, kind, status, command, error"}, "net": 28, "risk": "low", "verdict": "extract", "reason": "copy-icon-button.spec.ts RECORD and settings-ops-merged.spec.ts GIT_OP are 22-line literals whose 15 default fields equal gitOp; each shrinks to ~8 lines (~28 net). The other T21 spans (ADE agent step defaults in ade-v2-automations/ade-v2-review/automations-tabs, review repo literal) differ per test and are short."}
{"cluster": "T22", "files": [], "unionLines": 134, "helper": null, "net": 0, "risk": "low", "verdict": "keep", "reason": "Spans are the connect-and-expand UI sequence counted under T14 (postgres create+connect+expand) and T15 (connectFirst); paste-credentials and tabs spans are short distinct assertions."}
{"cluster": "T23", "files": [], "unionLines": 130, "helper": null, "net": 0, "risk": "low", "verdict": "keep", "reason": "Import blocks of ADE/config-sync/repo specs; each imports the helpers it uses. Nothing to extract."}
{"cluster": "T24", "files": [], "unionLines": 130, "helper": null, "net": 0, "risk": "low", "verdict": "keep", "reason": "4-6 line per-test CONTROL with tabsList(httpRequestTab/grpcTab) and relaunch; tab payloads differ per test and a wrapper would save ~2 lines per site (~16 total) while hiding the seeded tab."}
```

Vocab after T-ui (`p825/vocab.txt`):

```
agent sandbox tool denials
byte-budget lru cache
clipboard copy and read
coalesce in-flight calls
config file edit (read-modify-save with conflict retry)
config folder store (list read save hash watch)
debounce and throttle
dialog and modal surface
dom event listener
error to ipc code mapping
in-process event bus
file watching
git diff and patch
id generation
in-memory ts cache
list virtualization
local storage sync
loopback mcp http server
monaco edit keys and undoable replace
number date size formatting
path match and glob
polling timer
go string quote and escape
retry with backoff
run git command
spawn a process
studio view runtime (connection gate, runtime and page stores)
supervised process run (own session, timeout, graceful cancel)
yaml edit keeping comments
tree model
markdown render
sql query build
studio view shell
config validation
file to db projection
delete or patch record
save record
desktop app startup
single-instance lock
composition root wiring
process tree memory measure
db op scheduler (run, cancel, list running ops)
per-connection rate throttle
live adapter connect and teardown
cached db page read
agent task board
workflow run engine
agent session tracker
task branch rebase run
workflow step library
journaled multi-file write with rollback
agent api request send under policy
api variable substitution
http host allow rule
desktop notification routing
agent usage limit tracking
postman import
gated secret reveal
secret value masking in output
app menu template
native file dialog
window tab persistence and move
git window connection registry
cli locate and version probe
ttl result cache
code search over repo files
file write with base-hash conflict
repo import
app home paths and layout
shared config pull from git
three-way config merge
db connection lifecycle (connect, disconnect, test)
datagrip connection import
macos keychain password read
mcp tool call audit log
db mcp tool server
agent approval broker
statement permission gate
external editor launch
db page and count cache with generations
agent shell command parse (no eval)
command effect classification
exec rule policy (allow, ask, deny)
default file handler registration
file type extension registry
generated block splice into file
git credential prompt broker
private unix socket listener
git error classification
git repo change watch
persistent git cat-file session
paged git log walk
git output parse and argv build
git credential prompt relay
code host provider registry
code host provider via cli
code host link parse
supervised process run
git write op argv build
git progress parse
git in-progress operation detect
git path unicode normalize
git op preflight classification
git status summary
user shell script run
branch review base resolution
review comment store
line range projection across diff
git ipc method table
git repo session registry
git commit search
git auto fetch
change request sync
git op run with preflight
columnar commit store and chunk pack
credit-gated chunk stream
grpc call client
grpc schema resolve and cache
outbound http request send
native image clipboard write
kept variable store with ttl expiry
trusted lan network detect
os owner authentication prompt
pii column masking
unmasked column review
mask rule store
config folder store
mcp bearer token mint and verify
phone terminal websocket bridge
terminal output replay ring
mobile web server on lan
mobile device pairing
mobile event stream hub
external file open to tabs
operation log
git spawn recording
columnar page codec and builders
postman export
pre-connect process supervisor
validation proof session review
image format check
explain plan normalize
repo settings store
restart session restore offers
sqlite db open and migrate
mcp table allow list
task file submit pipeline
unified text diff
content-addressed blob store
task folder file store
db tree metadata cache
tracked item update diff
agent settings file store
agent launch settings prepare
agent settings render per provider
agent context file store
agent run mcp tool server
agent config import and export
agent config backup and restore
agent sandbox profile (seatbelt policy)
sandbox denial tracking
loopback connect proxy with host allowlist
window event emit (signal, broadcast)
event batch coalescing
app settings sections (validate, read, upsert)
settings leaf table store
window record store
app update check and install
release step planning (install stepping)
config secret and env reference resolve
credential shape detect
os desktop notification post
docker engine endpoint resolve (context, tls)
container log, stats and exec streams
container restore after engine restart
container edit and recreate
embedded server lifecycle
exclusive advisory file lock
file read and write seam (policy, atomic write)
go event debounce
git remote url normalize
agent provider registry
agent hook event queue
agent cli headless run
user mcp server list via agent cli
agent hook event server
mcp server install via agent cli
keep awake power assertion
iso time format and parse
byte stream line split
llm prompt registry and override store
prompt template render
prompt copy and style check
prompt size budget report
daily rolling log file
login shell argv build
login shell env probe
ordered pending queue
pending approval broker (fifo, timeout, approve/deny)
color palette names and validation
process root tracking
run outcome classification
script run lifecycle (start, stop, resume)
script schedule (cron fire)
run log store
script store and validation
secret encryption with keychain key
secret row store
app quit confirmation with flush
window open and bounds restore
sort order reindex
startup failure alert
pty terminal session
terminal move between windows (hold, adopt)
terminal escape strip and tail
rewrite protected token loss check
bounded local tool run
ndjson stdio worker process
db tls setup from sslmode
db connection config build (uri or fields)
sql identifier quoting
db column type class mapping
db read paging with cursor token
db connection set (per-database lru, single-flight dial)
json and xml beautify (lossless)
studio module boot (sync init, hydrate)
renderer debug hooks install
api collections tree view (select, drag, menu)
api variables matrix editor
push-invalidated query sync (bridge event to query refresh)
config file form queries (file, save, form, delete)
request history store (view, delete, clear)
approval review surface (per-kind renderers)
exec command token display
ipc bridge client (control, data, port events)
request status badge display
docker ui context binding
monaco editor host (completion, hover, diagnostics)
text find (pattern compile, match ranges)
large text chunked load
kept variable display (highlight, hover, expiry countdown)
reveal confirm and re-ask flow
db object tree filter and grouping
connection drag reorder
connection editor form
mask rule editor
credential paste parse
mermaid diagram render
element screenshot capture and save
command palette commands
connection state store (renderer)
conflict overwrite confirm and resend
column type icon and color
sql console run (statement split, run, explain)
sql completion and diagnostics
console text format
console transaction tracking
table definition view (columns, indexes, constraints)
document edit (editor, save, insert, delete)
immediate row mutation (insert, update, delete)
staged cell edits (pending changes, reconcile)
foreign key row preview
grid paste into cells
slickgrid cell display and editor
grpc request view
http request view
key-value pane
clipboard row formats (tsv, csv, json, insert)
edit buffer (dirty, beautify, revert)
cell value format detect
cell value codec (hex, base64, timestamp)
cell value generate
ejson document parse
document page stats worker job
document tree render
editable name-value rows table
paged view store (page, search, navigation)
in-page search with match index
column width measure
paged load run
request op lifecycle (begin, stop, fail)
request tab save
slickgrid data source and selection
grid selection copy
stream message produce and delete
filter history menu
object upload dialog
exec rule editor
studio start page
studio mcp settings panes
parse worker job queue (inline fallback, abort)
mobile app shell and routing
mobile sse stream with reconnect
mobile pairing auth state
mobile http client (json, idempotency key, 401 handler)
ade read-side push upkeep (single-flight refetch, run merge, log append)
approval kind definitions (zod payload)
agent session reply send
later shelf capture and reorder
ade plan view model (cards, groups, needs)
remote terminal websocket client (offset resume, reconnect)
ade task write mutations
desktop renderer boot and app shell
ade task server-state queries and mutations
confirm-run dialog action
agent file editor (load, save, guard)
task links and artifacts (add, edit, group)
automation script run chips
needs-you attention list
workflow graph model (layout, routes, steps)
branch graph and rebase actions
task progress walk
agent context editor pane
task details timeline and chain
task disk change accept and discard
agent prompt dialog flow (compose, deliver, launch)
agent turn completion watch
task file tree and search
needs-you item actions
rich-text notes editor (tiptap markdown)
task panel header actions
workflow step move
plan drag reorder
agent config port queries and dialogs
pull request status glyph
repos page (list navigation, config pick)
repo folder list (add, watch, hide, remove)
code review window (files, comments, host sync)
review working-tree diff marking
task run action and preview
required services gate
agent session list and actions
agent session view model
task agent launch
agent settings pane with secrets
quick task capture
stage handover dialog
ade op progress store (loading, mirror)
ade ui stores (board, dialogs, terminals)
workflow draft store
agents status summary
tracked updates feed (seen marking)
workflow graph editor canvas
workflow yaml editor with validation
workflow step inspector form
task status set editor
hotkey chord capture
quick capture window
config sync review window
opened files window
repo config form editor
git panel repo list
git bound rpc transport (cancel, window reset)
git graph stream
git repo hold
per-repo reactive state map
repo worktree list
session restore dialog
app keyboard commands (tabs, module actions)
tab store and workspace tabs
app settings store (renderer)
repo file tabs open
in-editor file edit with hash-guarded save
inline git blame annotation
diff editor view (layout, navigation)
monaco model registry (uri, lifecycle)
workbench shell host (modes, tab views)
settings dialog panes
mobile access pane (qr, network trust)
request saved-form conversion and dirty check
request header and metadata completions
curl command parse and export
dynamic value generation (faker)
raw http request text edit (generate, parse)
docker resource queries
docker resource views (list, detail, logs, stats)
container edit form (in-place vs recreate)
container edit diff (pending changes, three-way merge)
container edit draft store
container exec session store
container stats subscription
ui test bridge mocks
git graph lane layout
git repo settings schema (defaults, coerce)
git stream frame codec
git stream channel (frame delivery)
git ui app mount
git bridge client (request, stream, events)
commit grid view
commit detail pane
git op dialogs (branch, checkout, pull, stash, tag, worktree)
graph layout worker client
file type icon mapping
commit grid columns and fit
sql statement split (quote and comment aware)
sql lexical scan and lint
connection uri parse and format
binary ipc frame decode
name to color hue mapping
shared display components (empty state, chips, tooltips)
unsaved changes discard guard
pane resize (drag, keyboard)
i18n catalog and translate (pseudo-locale)
agent info queries
automations panel (script list, groups, reorder)
script edit form (params, smart, schedule)
run restore banner and dialog
script run dialog (params, preview)
script run list and log view
script schedule confirm and next fires
smart script settings (model, tools, vars)
async action state (pending, error)
keyboard list navigation (active descendant, tree)
coded error normalize
confirm dialog
context menu
branch and project pickers
config form draft (leaf diff to file edits)
field autocomplete ranking
mongo and redis syntax highlight
ansi log render and tail
llm prompts editor pane
text prompt dialog
app prompts host (quit, update)
font availability check
appearance settings fields
keyboard shortcut registry
tab kind registry
terminal file path links
terminal host view (xterm)
e2e app launch harness (build lock, health)
ui copy contract check
shared ui test scenarios
unit test fakes (socket, stream, events)
```

## Unit T-unit

Audit: `{"unit":"T-unit","agent":"a694c004c94cc36f6","fresh":69242,"total":892213,"steps":11,"model":"claude-opus-5-5","seconds":62,"codegraph":2,"forbidden":["/p825\\/(?:prompts|cards|slices|arm|clones|pool|exclusions|vocab|groups|test-clones)/"],"clusters":6,"lines":6,"extract":0,"net":0,"problems":["U04 verdict undefined"],"overHardStop":false}`

Output (`p825/units/T-unit.jsonl`):

```jsonl
{"cluster":"U01","files":["apps/kira-space/tests/ipc/clickhouse/clickhouse.fixture.ts","apps/kira-space/tests/ipc/mysql/mysql.fixture.ts"],"unionLines":292,"helper":null,"net":0,"risk":"low","verdict":"keep","reason":"Both files are generated by internal/ipcfixture/<adapter>_test.go under KIRA_IPC_FIXTURES=write with a 'do not hand-edit' header; docs/architecture/testing.md says <adapter>.fixture.ts is generated and never hand-written. The repeated connect caps, column and page blocks are real captured responses, and they already differ per engine (UInt32 vs int, isPrimaryKey, strategy offset vs keyset). tests/unit/ipc-fixture-sync.spec.ts compares each file to its JSON capture, so a shared TS table would break the anti-drift guarantee."}
{"cluster":"U02","files":["apps/kira-space/tests/ipc/clickhouse/clickhouse.fixture.ts","apps/kira-space/tests/ipc/mariadb/mariadb.fixture.ts"],"unionLines":283,"helper":null,"net":0,"risk":"low","verdict":"keep","reason":"Generated IPC fixture modules ('Generated by apps/kira-space/internal/ipcfixture/mariadb_test.go ... do not hand-edit'), so their repeated connection summary, caps and tree blocks are captured backend output. They differ per adapter (color, serverVersion, caps such as pagination). A hand-written shared fixture would replace output the generator rewrites and ipc-fixture-sync.spec.ts checks. If duplication matters, the generator is the place to change, not the test code."}
{"cluster":"U03","files":["apps/kira-space/tests/ipc/mariadb/mariadb.fixture.ts","apps/kira-space/tests/ipc/mysql/mysql.fixture.ts"],"unionLines":245,"helper":null,"net":0,"risk":"low","verdict":"keep","reason":"Same as U01 and U02: these are generated fixtures with tree:children and data snapshots captured from real MariaDB and MySQL containers. The overlap reflects the shared kira_test seed schema, not copy-paste. Pulling it into a shared module would mean hand-editing generated files and breaking the generator plus sync-spec round trip."}
{"cluster":"U04","files":["packages/git-ui/src/state/changeRequests.spec.ts","packages/git-ui/src/state/working.spec.ts","packages/git-ui/src/state/repoSettings.spec.ts","packages/git-ui/src/state/reviewFiles.spec.ts"],"unionLines":221,"helper":{"path":"packages/git-ui/src/testing/fakeTransport.ts","api":"export function stateOnFake<S>(make: (bridge: BridgeClient) => S, options?: { repoId?: string; onRequest?: FakeTransport['onRequest'] }): { transport: FakeTransport; state: S } (new FakeTransport, set onRequest if given, wrap it in BridgeClient, build state via make, call setRepoId(repoId) when given, return both)"},"net":80,"risk":"low","reason":"Extend the existing testing/fakeTransport.ts rather than add a new module. changeRequests.spec.ts repeats the same 4-line setup (new FakeTransport, new BridgeClient, new ChangeRequestState, setRepoId(REPO)) in 19 tests; this helper turns each into 1 line (saves 57). working.spec.ts saves about 16, repoSettings.spec.ts 7 x 2, and reviewFiles.spec.ts 6 x 2. The helper adds about 12 lines and the import changes cost a few more, for about 80 net. Only plumbing is hidden: each test's onRequest script and expect assertions stay inline, and ops.spec.ts already uses local setUp() helpers for the same pattern. graphView.spec.ts uses RaceTransport plus a LayoutClient, so this helper does not fit it. Its duplicated deferred LayoutClient (319-341 and 392-415, about 11 lines saved) is a separate local-helper option and is not counted here."}
{"cluster":"U05","files":["apps/kira-space/tests/ipc/mariadb/mariadb.fixture.ts","apps/kira-space/tests/support/seeds/md5Rows.ts"],"unionLines":204,"helper":null,"net":0,"risk":"low","verdict":"keep","reason":"mariadb.fixture.ts is generated by internal/ipcfixture/mariadb_test.go, and its 100 md5 rows are a captured data:read response from the real container. They cannot import the hand-written MD5_ROWS seed table that tests/ui/studio specs use. Making the generated file import md5Rows.ts would mean hand-editing generated output and break the ipc-fixture-sync check."}
{"cluster":"U06","files":["apps/kira-space/tests/ipc/sqs/sqs.fixture.ts"],"unionLines":176,"helper":null,"net":0,"risk":"low","verdict":"keep","reason":"sqs.fixture.ts is generated by internal/ipcfixture/sqs_test.go ('do not hand-edit'). The two near-identical kira:tree:definition snapshots are separate captured calls, refresh:false and refresh:true, each keyed by its own args. They are intentionally distinct entries in the generated output, not hand duplication."}
```

Vocab after T-unit (`p825/vocab.txt`):

```
agent sandbox tool denials
byte-budget lru cache
clipboard copy and read
coalesce in-flight calls
config file edit (read-modify-save with conflict retry)
config folder store (list read save hash watch)
debounce and throttle
dialog and modal surface
dom event listener
error to ipc code mapping
in-process event bus
file watching
git diff and patch
id generation
in-memory ts cache
list virtualization
local storage sync
loopback mcp http server
monaco edit keys and undoable replace
number date size formatting
path match and glob
polling timer
go string quote and escape
retry with backoff
run git command
spawn a process
studio view runtime (connection gate, runtime and page stores)
supervised process run (own session, timeout, graceful cancel)
yaml edit keeping comments
tree model
markdown render
sql query build
studio view shell
config validation
file to db projection
delete or patch record
save record
desktop app startup
single-instance lock
composition root wiring
process tree memory measure
db op scheduler (run, cancel, list running ops)
per-connection rate throttle
live adapter connect and teardown
cached db page read
agent task board
workflow run engine
agent session tracker
task branch rebase run
workflow step library
journaled multi-file write with rollback
agent api request send under policy
api variable substitution
http host allow rule
desktop notification routing
agent usage limit tracking
postman import
gated secret reveal
secret value masking in output
app menu template
native file dialog
window tab persistence and move
git window connection registry
cli locate and version probe
ttl result cache
code search over repo files
file write with base-hash conflict
repo import
app home paths and layout
shared config pull from git
three-way config merge
db connection lifecycle (connect, disconnect, test)
datagrip connection import
macos keychain password read
mcp tool call audit log
db mcp tool server
agent approval broker
statement permission gate
external editor launch
db page and count cache with generations
agent shell command parse (no eval)
command effect classification
exec rule policy (allow, ask, deny)
default file handler registration
file type extension registry
generated block splice into file
git credential prompt broker
private unix socket listener
git error classification
git repo change watch
persistent git cat-file session
paged git log walk
git output parse and argv build
git credential prompt relay
code host provider registry
code host provider via cli
code host link parse
supervised process run
git write op argv build
git progress parse
git in-progress operation detect
git path unicode normalize
git op preflight classification
git status summary
user shell script run
branch review base resolution
review comment store
line range projection across diff
git ipc method table
git repo session registry
git commit search
git auto fetch
change request sync
git op run with preflight
columnar commit store and chunk pack
credit-gated chunk stream
grpc call client
grpc schema resolve and cache
outbound http request send
native image clipboard write
kept variable store with ttl expiry
trusted lan network detect
os owner authentication prompt
pii column masking
unmasked column review
mask rule store
config folder store
mcp bearer token mint and verify
phone terminal websocket bridge
terminal output replay ring
mobile web server on lan
mobile device pairing
mobile event stream hub
external file open to tabs
operation log
git spawn recording
columnar page codec and builders
postman export
pre-connect process supervisor
validation proof session review
image format check
explain plan normalize
repo settings store
restart session restore offers
sqlite db open and migrate
mcp table allow list
task file submit pipeline
unified text diff
content-addressed blob store
task folder file store
db tree metadata cache
tracked item update diff
agent settings file store
agent launch settings prepare
agent settings render per provider
agent context file store
agent run mcp tool server
agent config import and export
agent config backup and restore
agent sandbox profile (seatbelt policy)
sandbox denial tracking
loopback connect proxy with host allowlist
window event emit (signal, broadcast)
event batch coalescing
app settings sections (validate, read, upsert)
settings leaf table store
window record store
app update check and install
release step planning (install stepping)
config secret and env reference resolve
credential shape detect
os desktop notification post
docker engine endpoint resolve (context, tls)
container log, stats and exec streams
container restore after engine restart
container edit and recreate
embedded server lifecycle
exclusive advisory file lock
file read and write seam (policy, atomic write)
go event debounce
git remote url normalize
agent provider registry
agent hook event queue
agent cli headless run
user mcp server list via agent cli
agent hook event server
mcp server install via agent cli
keep awake power assertion
iso time format and parse
byte stream line split
llm prompt registry and override store
prompt template render
prompt copy and style check
prompt size budget report
daily rolling log file
login shell argv build
login shell env probe
ordered pending queue
pending approval broker (fifo, timeout, approve/deny)
color palette names and validation
process root tracking
run outcome classification
script run lifecycle (start, stop, resume)
script schedule (cron fire)
run log store
script store and validation
secret encryption with keychain key
secret row store
app quit confirmation with flush
window open and bounds restore
sort order reindex
startup failure alert
pty terminal session
terminal move between windows (hold, adopt)
terminal escape strip and tail
rewrite protected token loss check
bounded local tool run
ndjson stdio worker process
db tls setup from sslmode
db connection config build (uri or fields)
sql identifier quoting
db column type class mapping
db read paging with cursor token
db connection set (per-database lru, single-flight dial)
json and xml beautify (lossless)
studio module boot (sync init, hydrate)
renderer debug hooks install
api collections tree view (select, drag, menu)
api variables matrix editor
push-invalidated query sync (bridge event to query refresh)
config file form queries (file, save, form, delete)
request history store (view, delete, clear)
approval review surface (per-kind renderers)
exec command token display
ipc bridge client (control, data, port events)
request status badge display
docker ui context binding
monaco editor host (completion, hover, diagnostics)
text find (pattern compile, match ranges)
large text chunked load
kept variable display (highlight, hover, expiry countdown)
reveal confirm and re-ask flow
db object tree filter and grouping
connection drag reorder
connection editor form
mask rule editor
credential paste parse
mermaid diagram render
element screenshot capture and save
command palette commands
connection state store (renderer)
conflict overwrite confirm and resend
column type icon and color
sql console run (statement split, run, explain)
sql completion and diagnostics
console text format
console transaction tracking
table definition view (columns, indexes, constraints)
document edit (editor, save, insert, delete)
immediate row mutation (insert, update, delete)
staged cell edits (pending changes, reconcile)
foreign key row preview
grid paste into cells
slickgrid cell display and editor
grpc request view
http request view
key-value pane
clipboard row formats (tsv, csv, json, insert)
edit buffer (dirty, beautify, revert)
cell value format detect
cell value codec (hex, base64, timestamp)
cell value generate
ejson document parse
document page stats worker job
document tree render
editable name-value rows table
paged view store (page, search, navigation)
in-page search with match index
column width measure
paged load run
request op lifecycle (begin, stop, fail)
request tab save
slickgrid data source and selection
grid selection copy
stream message produce and delete
filter history menu
object upload dialog
exec rule editor
studio start page
studio mcp settings panes
parse worker job queue (inline fallback, abort)
mobile app shell and routing
mobile sse stream with reconnect
mobile pairing auth state
mobile http client (json, idempotency key, 401 handler)
ade read-side push upkeep (single-flight refetch, run merge, log append)
approval kind definitions (zod payload)
agent session reply send
later shelf capture and reorder
ade plan view model (cards, groups, needs)
remote terminal websocket client (offset resume, reconnect)
ade task write mutations
desktop renderer boot and app shell
ade task server-state queries and mutations
confirm-run dialog action
agent file editor (load, save, guard)
task links and artifacts (add, edit, group)
automation script run chips
needs-you attention list
workflow graph model (layout, routes, steps)
branch graph and rebase actions
task progress walk
agent context editor pane
task details timeline and chain
task disk change accept and discard
agent prompt dialog flow (compose, deliver, launch)
agent turn completion watch
task file tree and search
needs-you item actions
rich-text notes editor (tiptap markdown)
task panel header actions
workflow step move
plan drag reorder
agent config port queries and dialogs
pull request status glyph
repos page (list navigation, config pick)
repo folder list (add, watch, hide, remove)
code review window (files, comments, host sync)
review working-tree diff marking
task run action and preview
required services gate
agent session list and actions
agent session view model
task agent launch
agent settings pane with secrets
quick task capture
stage handover dialog
ade op progress store (loading, mirror)
ade ui stores (board, dialogs, terminals)
workflow draft store
agents status summary
tracked updates feed (seen marking)
workflow graph editor canvas
workflow yaml editor with validation
workflow step inspector form
task status set editor
hotkey chord capture
quick capture window
config sync review window
opened files window
repo config form editor
git panel repo list
git bound rpc transport (cancel, window reset)
git graph stream
git repo hold
per-repo reactive state map
repo worktree list
session restore dialog
app keyboard commands (tabs, module actions)
tab store and workspace tabs
app settings store (renderer)
repo file tabs open
in-editor file edit with hash-guarded save
inline git blame annotation
diff editor view (layout, navigation)
monaco model registry (uri, lifecycle)
workbench shell host (modes, tab views)
settings dialog panes
mobile access pane (qr, network trust)
request saved-form conversion and dirty check
request header and metadata completions
curl command parse and export
dynamic value generation (faker)
raw http request text edit (generate, parse)
docker resource queries
docker resource views (list, detail, logs, stats)
container edit form (in-place vs recreate)
container edit diff (pending changes, three-way merge)
container edit draft store
container exec session store
container stats subscription
ui test bridge mocks
git graph lane layout
git repo settings schema (defaults, coerce)
git stream frame codec
git stream channel (frame delivery)
git ui app mount
git bridge client (request, stream, events)
commit grid view
commit detail pane
git op dialogs (branch, checkout, pull, stash, tag, worktree)
graph layout worker client
file type icon mapping
commit grid columns and fit
sql statement split (quote and comment aware)
sql lexical scan and lint
connection uri parse and format
binary ipc frame decode
name to color hue mapping
shared display components (empty state, chips, tooltips)
unsaved changes discard guard
pane resize (drag, keyboard)
i18n catalog and translate (pseudo-locale)
agent info queries
automations panel (script list, groups, reorder)
script edit form (params, smart, schedule)
run restore banner and dialog
script run dialog (params, preview)
script run list and log view
script schedule confirm and next fires
smart script settings (model, tools, vars)
async action state (pending, error)
keyboard list navigation (active descendant, tree)
coded error normalize
confirm dialog
context menu
branch and project pickers
config form draft (leaf diff to file edits)
field autocomplete ranking
mongo and redis syntax highlight
ansi log render and tail
llm prompts editor pane
text prompt dialog
app prompts host (quit, update)
font availability check
appearance settings fields
keyboard shortcut registry
tab kind registry
terminal file path links
terminal host view (xterm)
e2e app launch harness (build lock, health)
ui copy contract check
shared ui test scenarios
unit test fakes (socket, stream, events)
```
