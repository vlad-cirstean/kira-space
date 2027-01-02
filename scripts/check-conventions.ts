#!/usr/bin/env bun
/**
 * Code convention guard N1-N35. Every hit fails; only N28 has a lower-only baseline.
 *
 * N1 file names (.ts camelCase, .vue PascalCase). N2 no `.test.ts`. N3 no util/utils/helpers
 * folder. N4 Pinia id is the export name minus `use`/`create` and `Store`. N5 event names are
 * `kira:<scope>:<name>` in camelCase. N6 the Go (`internal/ipcerr/codes.go`) and TS
 * (`packages/shared/domain/errorCodes.ts`) error-code registries match, with no retired-code
 * registry (`Legacy` in Go, `LEGACY_ERROR_CODES` in TS). N7 migrations are
 * `NNNN_<phase>_<slug>.sql` with no TEXT `*_at` column (storage ones from 0083 also `STRICT`).
 *
 * N8 no spec helper (3+ lines) copied into 2+ specs or from a `support` or
 * `workbench/testing/ui` export. N9 no non-spec `.ts` under a package `components/` dir outside
 * `components/ui`. N10 a `.vue` over 600 lines needs a named engine-host exemption. N12 a
 * `state/` dir holds 2+ files and menu builders live in `menu.ts`.
 *
 * N15 no tracked PNG under `screenshots/` or `site/` (product shots are WebP), no tracked WebP
 * under `screenshots/` (CI generates them); `-snapshots` baselines under `site/tests` stay PNG.
 *
 * N16 no string-literal SQL passed to `Exec`/`Query`/`QueryRow`/`Prepare` and no `Interpolate(`
 * in Go files that run SQL on `kira.db`: statements come from `internal/sqlb`. Two raw spots
 * stay in `RAW_SQL_ALLOW`.
 *
 * N17 a dialog `<Button>` carries the variant its label means: approve/accept/allow/send need
 * `dialog-approve`, deny/reject/withhold/dontSend `dialog-deny`, delete/remove/archive/discard/
 * force `dialog-danger`; no `dialog*` variant takes a `text|bg|border-error|ok|warn` class.
 * Exception: `<!-- conventions-allow N17: reason -->` before the element.
 *
 * N18 selection stays neutral: selection and focus tokens are grey, xterm reads only
 * grey tokens for selection keys, `::selection` is themed, and no selection variant or
 * `selected ?` expression picks a blue utility or CSS rule.
 *
 * N19 every generated `ShortcutId` has a display site in a GPUI crate or a reason in
 * `SHORTCUT_NO_CONTROL`. Heuristic: it cannot prove the shown control runs the same handler; the
 * UI spec does.
 *
 * N20 a `<style>` block in `.vue`/`.astro` starts with `Kept CSS: <reason>`, a template has no
 * static `style` attribute, and a tracked `.css` outside `docs/` is in `CSS_FILES_OK`.
 *
 * N21 no history in a comment of tracked Go, Rust, TS, Vue, CSS, Astro, shell, YAML or SQL: a phase
 * id (`P` plus digits), plan section mark (except a living-doc ref such as `PACKAGING.md`), plan
 * iteration, plan or review decision id, or `docs/v<ch>/` and `plans/P` pointer. A comment that
 * must name one (a percentile such as `P99`) carries `conventions-allow N21: reason`.
 *
 * N22 no broken comment block: ending mid-sentence (`,`, `(`, ` -` or a dangling `the`, `and`,
 * `of`) or holding unmatched brackets once code literals are removed. Exception:
 * `conventions-allow N22: reason` on its first line or the line before.
 *
 * N23 no comment-only line over 100 columns (tab width 4). URL, single-token and directive lines
 * are exempt. Exception: `conventions-allow N23: reason` on the line or the line before.
 *
 * N24 no model literal (`haiku`, `sonnet`, `opus` as a word, or `claude-<family>`) in a string of a
 * tracked Go file under `apps/<app>/tests/claude/`: every real claude run uses `claudeModel`, which
 * `helpers_test.go` declares once. Comments are not pins. No allow marker.
 *
 * N25 Kira adds no rule, gate, refusal or sandbox the owner did not configure: no deny-list write, block flag or key, refusing hook
 * answer, deny tool rule literal or hard-coded sandbox (`agentsandbox.Input{`, `AccessWrite`,
 * `AccessRead`, `LaunchSandbox{`, `.WriteSandbox()`) in tracked non-test Go under `apps/` and `internal/`, outside
 * the line allows of `AGENT_BLOCK_LINE_ALLOW` (owner-set rules rendered verbatim, owner-chosen
 * sandbox, the `Stop` reminder). The Rust crates that launch or configure agents (`kira-svc-agents`,
 * `-agentcfg`, `-agenthooks`, `-agentmcp`, `-agentport`, `-sandbox`, `-scripts`, `-scriptruns`,
 * `-settings`, `-terminal`, `-runner`, `kira-runner*`, `kira-assembly`, `kira-ade`) follow the same
 * rule with Rust patterns: also a permission mode, a narrowed tool list and any `"deny"` literal;
 * `N25_RUST_LINE_ALLOW` lists whole lines. An exec-unknown default or stop gate set on in
 * `kira-core` or `kira-svc-settings` fails too. No allow marker: a new entry is a visible edit of
 * this file.
 * Prompt text that forbids is caught by `checkprompts` (`offerProblems`), which sees each registry entry with its apps.
 *
 * N26 app code cannot tell it is under test, and no spec names its driver: outside the GPUI hook
 * module and test hosts, tracked Rust has no hook or `test-support` feature gate, no hook switch and
 * no `data-testid` literal; a spec under `tests/ui` never mentions GPUI or a driver switch.
 *
 * N30 app crates of the GPUI app read no system time or zone (`SystemTime`, `Instant`, `Timestamp`,
 * `Zoned` `::now`, `TimeZone::system`): `kira-core/src/clock.rs` owns them for the screens,
 * `kira-base/src/clock.rs` for the Rust backend, whose runtime deadlines are in
 * `kira-service/src/clock.rs`. The backend crate and the test host are outside.
 *
 * N28 a spec under `tests/ui` names no browser: no `@playwright/test` import, page script, route or
 * raw timeout, XPath, or class or tag selector (`parts.ts` owns those). Phone specs are exempt.
 * `scripts/checks/specNeutral.ts` holds the rule; it has no allow list.
 *
 * N29 UI text of the GPUI app is a constant of the generated catalog (`messages::catalog`):
 * outside `crates/kira-messages/` no Rust that names `kira_i18n` or `kira_messages` builds a
 * `Message` by hand, so a missing key stays a compile error.
 *
 * N31 in `.github/workflows/*.yml`, a job step `uses: ./.github/actions/rust` comes after a step
 * `uses: ./.github/actions/setup` in the same job whose `with.bun` is not `"false"`: on a cache miss
 * the Rust action compiles `kira-ui`, whose build script reads `node_modules`.
 *
 * N32 the crates of the Rust backend that hold services or config (`kira-svc-*`, `kira-assembly`,
 * `kira-config`) call no `std::fs`, `File::open`, `File::create` or `flock` outside tests:
 * `kira-files` owns file access.
 *
 * N33 the Rust Docker client (`kira-svc-docker/src`) reads no credential: no `config.json`
 * literal, no `DockerCredentials`, no `connect_with_` but the custom transport, and no PEM reading
 * outside `engine/tls.rs`, which reads from a path only. The docker CLI owns its credentials.
 *
 * N34 the Rust agent crates (`src` of `kira-svc-agents`, `-agentcfg`, `-agenthooks`, `-agentmcp`
 * and `-sandbox`, outside tests) read no credential of an agent CLI: they name none of its
 * credential or config files, run no command that prints or manages its logins, and write no
 * `Authorization` header but the placeholder of the OpenCode install snippet and the Claude hook
 * shim's `"Authorization: Bearer $KIRA_AGENT_HOOK_TOKEN"`, Kira's own token. `kira-svc-agentmcp`
 * is exempt from the header rule alone: it writes Kira's own bearer. A file named `sandbox.rs` may
 * name those files, to deny or allow them, and reads nothing at all. The CLI owns its credentials.
 * `kira-svc-agentport`, which opens config files of a CLI on a click, is held to all of it with no
 * exemption but one: its `targets.rs` spells `.claude.json` and `opencode.json`. It also names no
 * `.credentials.json`, and `apiKeyHelper` only in the `LOGIN_KEYS` list of `claude_import.rs`.
 *
 * N35 the Rust code host crates (`kira-svc-githost/src`, `kira-svc-changerequests/src`) touch no
 * credential of `gh` or `az`: no token command, variable or file, no auth header and no HTTP client
 * of their own. `azure/setup.rs` holds setup steps the user copies.
 */

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { specNeutralViolations } from './checks/specNeutral';

export type Rule =
  | 'N1'
  | 'N2'
  | 'N3'
  | 'N4'
  | 'N5'
  | 'N6'
  | 'N7'
  | 'N8'
  | 'N9'
  | 'N10'
  | 'N12'
  | 'N13'
  | 'N14'
  | 'N15'
  | 'N16'
  | 'N17'
  | 'N18'
  | 'N19'
  | 'N20'
  | 'N21'
  | 'N22'
  | 'N23'
  | 'N24'
  | 'N25'
  | 'N26'
  | 'N28'
  | 'N29'
  | 'N30'
  | 'N31'
  | 'N32'
  | 'N33'
  | 'N34'
  | 'N35';
export interface Hit {
  rule: Rule;
  path: string;
  message: string;
}

const REPO_ROOT = join(import.meta.dir, '..');
const SOURCE_ROOTS = ['apps/kira-space/frontend', 'packages'];
const SKIP_DIR = new Set([
  'node_modules',
  'dist',
  'bindings',
  'wire',
  'generated',
  'tests',
  'test',
  '__tests__',
  'db-fixtures',
  '.cache',
]);
const EVENT_FILES = [
  { path: 'packages/shared/protocol/events.ts', literal: /'(kira:[^']*)'/g },
  { path: 'internal/appevent/appevent.go', literal: /"(kira:[^"]*)"/g },
];
const GO_CODES_PATH = 'internal/ipcerr/codes.go';
const TS_CODES_PATH = 'packages/shared/domain/errorCodes.ts';
const GO_IDS_PATH = 'internal/ids/prefixes.go';
const TS_IDS_PATH = 'packages/shared/ids.ts';
const RS_IDS_PATH = 'apps/kira-space-gpui/crates/kira-base/src/ids.rs';
const EVENT_NAME = /^kira:[a-z][a-zA-Z]*:[a-z][a-zA-Z]*$/;
const MIGRATION_SETS: ReadonlyArray<{ dir: string; baseline: number; strictFrom?: number }> = [
  { dir: 'apps/kira-space-gpui/crates/kira-svc-store/migrations/review', baseline: 8 },
  {
    dir: 'apps/kira-space-gpui/crates/kira-svc-store/migrations/kira',
    baseline: 140,
    strictFrom: 83,
  },
];
const MIGRATION_NAME = /^(\d{4})_[a-z]\d+[a-z]?_[a-z0-9]+(?:_[a-z0-9]+)*\.sql$/;
const BAD_FOLDERS = new Set(['util', 'utils', 'helpers']);
const SPEC_ROOTS = [
  'apps/kira-space/tests/ui',
  'apps/kira-space/tests/visual',
  'apps/kira-space/tests/mobile',
];
const SUPPORT_ROOTS = ['apps/kira-space/tests/ui/support', 'packages/workbench/src/testing/ui'];
const STYLE_ROOTS = [...SOURCE_ROOTS, 'site/src'];
// Every hand-written CSS file kept. A new one needs a reason here.
const CSS_FILES_OK: Readonly<Record<string, string>> = {
  'apps/kira-space/frontend/mobile/styles.css': 'Tailwind root of the phone app',
  'apps/kira-space/frontend/src/ade/v2/tones.css': 'Tailwind tone utilities and tokens',
  'packages/theme/src/base.css': 'Tailwind root and document-wide baselines',
  'packages/theme/src/blame-annotation.css': 'Monaco decoration class names',
  'packages/theme/src/primitives.css': 'input auto-grow sizing; must stay unlayered',
  'packages/theme/src/review-decorations.css': 'Monaco decoration class names',
  'packages/theme/src/shadcn-bridge.css': 'Tailwind config: shadcn token bridge',
  'packages/theme/src/tailwind-core.css': 'Tailwind config: @theme, @utility',
  'packages/theme/src/tokens.css': 'design tokens',
  'site/src/styles/docs.css': 'Starlight overrides',
  'site/src/styles/global.css': 'Tailwind config: @theme, @utility, @keyframes',
  'site/src/styles/theme.css': 'site tokens',
};
const MAX_VUE_LINES = 600;
const STATE_ROOTS = ['apps/kira-space/frontend/src'];
/** One-file state dirs that cannot be renamed; each needs a reason. */
const ONE_FILE_STATE_OK: Readonly<Record<string, string>> = {
  'apps/kira-space/frontend/src/ade/v2/state': 'the phone app imports `@ade/state/adeDetailsList`',
};

export function fileNameHit(path: string): Hit | undefined {
  const name = path.slice(path.lastIndexOf('/') + 1);
  if (name.endsWith('.d.ts') || name.endsWith('.config.ts')) return undefined;
  if (name.endsWith('.vue')) {
    return /^[A-Z][a-zA-Z0-9]*\.vue$/.test(name)
      ? undefined
      : { rule: 'N1', path, message: 'component file name is not PascalCase' };
  }
  if (!name.endsWith('.ts')) return undefined;
  // `.worker` and `.check` are role suffixes, not word breaks.
  const base = name.replace(/(?:\.(?:worker|check|spec|test))?\.ts$/, '');
  return /^[a-z][a-zA-Z0-9]*$/.test(base)
    ? undefined
    : { rule: 'N1', path, message: 'module file name is not camelCase' };
}

export function testSuffixHit(path: string): Hit | undefined {
  return path.endsWith('.test.ts')
    ? { rule: 'N2', path, message: 'use the .spec.ts suffix' }
    : undefined;
}

export function folderHits(path: string): Hit[] {
  const dirs = path.split('/').slice(0, -1);
  return BAD_FOLDERS.has(dirs.at(-1) ?? '')
    ? [{ rule: 'N3', path: dirs.join('/'), message: 'use lib/ for helpers' }]
    : [];
}

export function piniaHits(path: string, source: string): Hit[] {
  const hits: Hit[] = [];
  for (const m of source.matchAll(/defineStore\(\s*'([^']*)'/g)) {
    const before = source.slice(0, m.index);
    const exp = [...before.matchAll(/export (?:const|function) (?:use|create)(\w+)/g)].at(-1);
    if (!exp) continue;
    const stem = (exp[1] ?? '').replace(/Store$/, '');
    const want = stem.charAt(0).toLowerCase() + stem.slice(1);
    if (m[1] !== want) {
      hits.push({
        rule: 'N4',
        path,
        message: `Pinia id '${m[1]}' should be '${want}'`,
      });
    }
  }
  return hits;
}

export function eventHits(path: string, source: string, literal: RegExp): Hit[] {
  const names = new Set([...source.matchAll(literal)].map((m) => m[1] ?? ''));
  const bad = [...names].filter((n) => !EVENT_NAME.test(n));
  return bad.length === 0
    ? []
    : [
        {
          rule: 'N5',
          path,
          message: `event names not kira:<scope>:<name> camelCase: ${bad.join(', ')}`,
        },
      ];
}

function codesOf(text: string): Set<string> {
  return new Set([...text.matchAll(/"?'?(E_[A-Z_]+)"?'?/g)].map((m) => m[1] ?? ''));
}

export function codeParityHits(goSource: string, tsSource: string): Hit[] {
  const goActive = new Set(
    [...goSource.matchAll(/\bCode\s*=\s*"(E_[A-Z_]+)"/g)].map((m) => m[1] ?? ''),
  );
  const tsActive = codesOf(
    tsSource.match(/export const ERROR_CODES = \[([\s\S]*?)\] as const/)?.[1] ?? '',
  );
  const onlyGo = [...goActive].filter((c) => !tsActive.has(c)).sort();
  const onlyTs = [...tsActive].filter((c) => !goActive.has(c)).sort();
  const parts = [
    onlyGo.length > 0 ? `only in Go: ${onlyGo.join(', ')}` : '',
    onlyTs.length > 0 ? `only in TS: ${onlyTs.join(', ')}` : '',
  ].filter(Boolean);
  const hits: Hit[] = [];
  if (parts.length > 0) {
    hits.push({
      rule: 'N6',
      path: TS_CODES_PATH,
      message: `error codes differ (${parts.join('; ')})`,
    });
  }
  if (/\bvar Legacy\b/.test(goSource) || /\bLEGACY_ERROR_CODES\b/.test(tsSource)) {
    hits.push({
      rule: 'N6',
      path: TS_CODES_PATH,
      message: 'retired-code registry (Go `Legacy` or TS `LEGACY_ERROR_CODES`); delete it',
    });
  }
  return hits;
}

export function idRegistryHits(goSource: string, tsSource: string, rustSource?: string): Hit[] {
  const names = new Map(
    [...goSource.matchAll(/^\s*(\w+)\s+Prefix\s*=\s*"([a-z]+)"/gm)].map(
      (m) => [m[1] ?? '', m[2] ?? ''] as const,
    ),
  );
  const go = new Map<string, number>();
  const sizes = goSource.match(/var sizes = map\[Prefix\]int\{([\s\S]*?)\n\}/)?.[1] ?? '';
  for (const m of sizes.matchAll(/(\w+):\s*(\d+)/g)) {
    go.set(names.get(m[1] ?? '') ?? `?${m[1]}`, Number(m[2]));
  }
  const ts = new Map<string, number>();
  const body = tsSource.match(/export const PREFIXES = \{([\s\S]*?)\} as const/)?.[1] ?? '';
  for (const m of body.matchAll(/(\w+):\s*(\d+)/g)) ts.set(m[1] ?? '', Number(m[2]));
  const diff: string[] = [];
  const against = (lang: string, theirs: ReadonlyMap<string, number>) => {
    for (const [p, n] of go)
      if (theirs.get(p) !== n) diff.push(`${p}: Go ${n}, ${lang} ${theirs.get(p) ?? 'missing'}`);
    for (const p of theirs.keys()) if (!go.has(p)) diff.push(`${p}: only in ${lang}`);
  };
  against('TS', ts);
  if (rustSource !== undefined) {
    const rust = new Map<string, number>();
    for (const m of rustSource.matchAll(/Self::\w+ => \("([a-z]+)", (\d+)\)/g))
      rust.set(m[1] ?? '', Number(m[2]));
    against('Rust', rust);
  }
  if (diff.length === 0) return [];
  return [{ rule: 'N13', path: TS_IDS_PATH, message: `id registry differs (${diff.join('; ')})` }];
}

export function rawIdHits(path: string, source: string): Hit[] {
  if (path === TS_IDS_PATH) return [];
  const hits: Hit[] = [];
  if (/\bcrypto\.randomUUID\s*\(|\brandomUUID\s*\(/.test(source)) {
    hits.push({ rule: 'N14', path, message: 'randomUUID; use newUuid from @shared/ids' });
  }
  if (/from\s+['"](?:nanoid|uuid)(?:\/[^'"]*)?['"]/.test(source)) {
    hits.push({ rule: 'N14', path, message: 'imports nanoid or uuid; use @shared/ids' });
  }
  if (/Math\.random\(\)\.toString\(36\)/.test(source)) {
    hits.push({ rule: 'N14', path, message: 'Math.random().toString(36); use @shared/ids' });
  }
  return hits;
}

export function migrationHits(
  dir: string,
  baseline: number,
  files: ReadonlyMap<string, string>,
  strictFrom = Number.POSITIVE_INFINITY,
): Hit[] {
  const hits: Hit[] = [];
  for (const [name, sql] of files) {
    const num = Number.parseInt(name.slice(0, 4), 10);
    if (!(num > baseline)) continue;
    const path = `${dir}/${name}`;
    if (!MIGRATION_NAME.test(name)) {
      hits.push({
        rule: 'N7',
        path,
        message: 'name must be NNNN_<phase>_<slug>.sql',
      });
    }
    if (/\b\w+_at\s+TEXT\b/i.test(sql)) {
      hits.push({
        rule: 'N7',
        path,
        message: 'TEXT *_at column (store an integer instant)',
      });
    }
    if (num >= strictFrom) {
      for (const m of sql.matchAll(/CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?(\w+)[^;]*;/gi)) {
        if (!/\)\s*STRICT\b/i.test(m[0])) {
          hits.push({
            rule: 'N7',
            path,
            message: `table ${m[1]} must be STRICT`,
          });
        }
      }
    }
  }
  return hits;
}

// Top-level function declarations and arrow-function consts; data constants are not helpers.
const TOP_LEVEL_DECL =
  /^(?:export\s+)?(?:async\s+)?(?:function\s+(\w+)|const\s+(\w+)\s*(?::[^=\n]+)?=\s*(?:async\s*)?(?:\([^)\n]*\)|\w+)\s*(?::[^=\n]+)?=>)/gm;

// One- and two-line locator/alias helpers are cheaper to keep local than to import.
const MIN_HELPER_LINES = 3;

/** Whitespace-normalised text of each top-level helper, keyed by name (copy-paste detection). */
function declaredBodies(source: string): Map<string, string> {
  const lines = source.split('\n');
  const out = new Map<string, string>();
  for (const m of source.matchAll(TOP_LEVEL_DECL)) {
    const name = m[1] ?? m[2] ?? '';
    if (name === '') continue;
    const start = source.slice(0, m.index).split('\n').length - 1;
    let end = start;
    if (!/[;}]\s*$/.test(lines[start] ?? '')) {
      while (
        end < lines.length - 1 &&
        !(/^[})\]]/.test(lines[end + 1] ?? '') && !/\{\s*$/.test(lines[end + 1] ?? ''))
      )
        end++;
      end = Math.min(end + 1, lines.length - 1);
    }
    if (end - start < MIN_HELPER_LINES - 1) continue;
    out.set(
      name,
      lines
        .slice(start, end + 1)
        .join('\n')
        .replace(/^export\s+/, '')
        .replace(/\s+/g, ' '),
    );
  }
  return out;
}

export function specHelperHits(
  specs: ReadonlyMap<string, string>,
  supports: ReadonlyMap<string, string>,
): Hit[] {
  const hits: Hit[] = [];
  const supportBody = new Map<string, { owner: string; body: string }>();
  for (const [path, source] of supports) {
    for (const [n, body] of declaredBodies(source)) supportBody.set(n, { owner: path, body });
  }
  const copies = new Map<string, string[]>();
  for (const [path, source] of specs) {
    for (const [n, body] of declaredBodies(source)) {
      const shared = supportBody.get(n);
      if (shared && shared.body === body) {
        hits.push({ rule: 'N8', path, message: `'${n}' copies the export of ${shared.owner}` });
      } else {
        const key = `${n}\u0000${body}`;
        copies.set(key, [...(copies.get(key) ?? []), path]);
      }
    }
  }
  for (const [key, paths] of copies) {
    if (paths.length < 2) continue;
    const name = key.slice(0, key.indexOf('\u0000'));
    for (const path of paths) {
      hits.push({
        rule: 'N8',
        path,
        message: `'${name}' is copied in ${paths.length} spec files; move it to support/`,
      });
    }
  }
  return hits;
}

export function componentsTsHit(path: string): Hit | undefined {
  const dirs = path.split('/').slice(0, -1);
  if (!path.endsWith('.ts') || /\.(?:spec|test|d)\.ts$/.test(path)) return undefined;
  if (!/^packages\/[^/]+\/src\//.test(path) || !dirs.includes('components')) return undefined;
  const afterComponents = dirs.slice(dirs.lastIndexOf('components') + 1);
  return afterComponents[0] === 'ui'
    ? undefined
    : { rule: 'N9', path, message: 'components/ holds .vue files only; move to lib/' };
}

export function oversizeVueHit(path: string, source: string): Hit | undefined {
  if (!path.endsWith('.vue')) return undefined;
  const lines = source.split('\n').length;
  if (lines <= MAX_VUE_LINES) return undefined;
  return { rule: 'N10', path, message: `${lines} lines; split it (limit ${MAX_VUE_LINES})` };
}

/** N19: ids with no control to carry a hint; each needs a reason. */
export const SHORTCUT_NO_CONTROL: Readonly<Record<string, string>> = {
  'menu.open': 'context-menu key: OS convention like right-click, no button runs it',
  'list.moveUp': 'keyboard reorder; no control moves an item, drag only',
  'list.moveDown': 'keyboard reorder; no control moves an item, drag only',
  'list.moveLeft': 'keyboard reorder; no control moves an item, drag only',
  'list.moveRight': 'keyboard reorder; no control moves an item, drag only',
  'editor.suggest': 'completion popup opens from typing; no control',
  'tree.selectAll': 'no Select all control',
};

const RUST_SHORTCUTS_PATH = 'apps/kira-space-gpui/crates/kira-core/src/shortcuts/generated.rs';
const RUST_DISPLAY =
  /(?:\b(?:chord|hint)\(\s*(?:[\w:]+\s*,\s*)?|\.chorded\(\s*|\bSome\(\s*)(?:\w+::)*ShortcutId::(\w+)/g;

/** N19: a tooltip or button (`chord`), a menu entry (`chorded`, `Some(id)`, the
 * app menu's `chord(message, id)`) or a text (`hint`). `variants` maps a `ShortcutId` variant to
 * its id. Test modules show nothing. */
export function rustShortcutDisplayHits(
  variants: ReadonlyMap<string, string>,
  sources: ReadonlyMap<string, string>,
  noControl: Readonly<Record<string, string>> = SHORTCUT_NO_CONTROL,
): Hit[] {
  const shown = new Set<string>();
  for (const src of sources.values()) {
    const shipped = src.split(/#\[cfg\(test\)\]\s*mod\s/)[0] ?? '';
    for (const m of shipped.matchAll(RUST_DISPLAY)) shown.add(variants.get(m[1] ?? '') ?? '');
  }
  const ids = new Set(variants.values());
  const unknown = Object.keys(noControl)
    .filter((id) => !ids.has(id))
    .map((id) => ({
      rule: 'N19' as const,
      path: RUST_SHORTCUTS_PATH,
      message: `SHORTCUT_NO_CONTROL names unknown id '${id}'`,
    }));
  const hidden = [...ids]
    .filter((id) => !shown.has(id) && !(id in noControl))
    .map((id) => ({
      rule: 'N19' as const,
      path: RUST_SHORTCUTS_PATH,
      message: `shortcut '${id}' has no display site (chord, hint, chorded or a menu entry); add one or a SHORTCUT_NO_CONTROL reason`,
    }));
  return [...unknown, ...hidden];
}

export function stateAndMenuNameHits(paths: readonly string[]): Hit[] {
  const hits: Hit[] = [];
  const stateFiles = new Map<string, number>();
  for (const path of paths) {
    const parts = path.split('/');
    const name = parts.at(-1) ?? '';
    if (!/\.(?:ts|vue)$/.test(name) || /\.(?:spec|test|d)\.ts$/.test(name)) continue;
    if (parts.at(-2) === 'state') {
      const dir = parts.slice(0, -1).join('/');
      stateFiles.set(dir, (stateFiles.get(dir) ?? 0) + 1);
    }
    if (/^(?:menus|menuItems)\.ts$|[a-z]Menu\.ts$/.test(name) && !name.startsWith('use')) {
      hits.push({ rule: 'N12', path, message: 'menu builder file must be named menu.ts' });
    }
  }
  for (const [dir, count] of stateFiles) {
    if (count < 2 && !(dir in ONE_FILE_STATE_OK))
      hits.push({ rule: 'N12', path: dir, message: 'a one-file state dir is state.ts' });
  }
  return hits;
}

function walk(root: string, skip: ReadonlySet<string> = SKIP_DIR): string[] {
  const out: string[] = [];
  const base = join(REPO_ROOT, root);
  // A moved or deleted root must fail here: scanning nothing passes every rule.
  if (!existsSync(base)) throw new Error(`check-conventions: scan root '${root}' is missing`);
  for (const rel of readdirSync(base, { recursive: true, encoding: 'utf8' })) {
    if (rel.split('/').some((seg) => skip.has(seg))) continue;
    out.push(`${root}/${rel}`);
  }
  return out.sort();
}

function readAll(paths: readonly string[]): Map<string, string> {
  return new Map(paths.map((p) => [p, readFileSync(join(REPO_ROOT, p), 'utf8')]));
}

function specHits(): Hit[] {
  const specPaths = SPEC_ROOTS.flatMap((root) =>
    walk(root, new Set(['node_modules'])).filter((p) => p.endsWith('.spec.ts')),
  );
  const supportPaths = SUPPORT_ROOTS.flatMap((root) =>
    walk(root, new Set(['node_modules'])).filter(
      (p) => p.endsWith('.ts') && !p.endsWith('.spec.ts'),
    ),
  );
  return specHelperHits(readAll(specPaths), readAll(supportPaths));
}

function shortcutHits(): Hit[] {
  const table = readFileSync(join(REPO_ROOT, RUST_SHORTCUTS_PATH), 'utf8');
  const variants = new Map(
    [...table.matchAll(/Self::(\w+) => "([\w.]+)"/g)].map((m) => [m[1] ?? '', m[2] ?? '']),
  );
  // The test host and the generated table itself show nothing to the user.
  const paths = walk('apps/kira-space-gpui/crates').filter(
    (p) =>
      p.endsWith('.rs') &&
      p !== RUST_SHORTCUTS_PATH &&
      !p.includes('/kira-testhost/') &&
      !/(?:\/tests\/|tests\.rs$)/.test(p),
  );
  return rustShortcutDisplayHits(variants, readAll(paths));
}

function fileHits(path: string, dirs: Set<string>): Hit[] {
  const hits: Hit[] = [];
  const read = (): string => readFileSync(join(REPO_ROOT, path), 'utf8');
  const componentsHit = componentsTsHit(path);
  if (componentsHit) hits.push(componentsHit);
  const big = path.endsWith('.vue') ? oversizeVueHit(path, read()) : undefined;
  if (big) hits.push(big);
  if (path.endsWith('.vue')) hits.push(...buttonVariantHits(path, read()));
  const nameHit = fileNameHit(path);
  if (nameHit) hits.push(nameHit);
  const suffixHit = testSuffixHit(path);
  if (suffixHit) hits.push(suffixHit);
  for (const h of folderHits(path)) dirs.add(JSON.stringify(h));
  if (path.endsWith('.ts') && !/\.(?:spec|test)\.ts$/.test(path))
    hits.push(...piniaHits(path, read()));
  if (!/\.(?:spec|test)\.ts$/.test(path)) hits.push(...rawIdHits(path, read()));
  return hits;
}

function imageHits(tracked: readonly string[]): Hit[] {
  return tracked
    .filter((path) =>
      path.endsWith('.webp')
        ? path.startsWith('screenshots/')
        : /^(?:screenshots|site)\//.test(path) &&
          !/^site\/tests\/(?:.*\/)?[^/]*-snapshots\//.test(path),
    )
    .map((path) => ({
      rule: 'N15' as const,
      path,
      message:
        'product screenshots are generated, not committed (run bun run screenshots); only the user-supplied install dialogs under site/src/assets/install/ and the share image under site/src/assets/share/ (bun run site:share-image) are committed WebP',
    }));
}

const SQL_DIR_ROOTS = ['apps/kira-space/internal/storage/repos'];
const SQL_FILES = [
  'internal/appstorage/window.go',
  'internal/appstorage/tabs.go',
  'internal/secrets/store.go',
  'internal/configfs/table.go',
  'apps/kira-space/internal/connfiles/projection.go',
  'apps/kira-space/internal/connfiles/loader.go',
  'apps/kira-space/internal/connfiles/secrets.go',
  'apps/kira-space/internal/apifiles/project.go',
  'apps/kira-space/internal/apifiles/store.go',
  'apps/kira-space/internal/apifiles/lifecycle.go',
  'apps/kira-space/internal/environments/secrets.go',
  'apps/kira-space/internal/environments/store.go',
  'apps/kira-space/internal/environments/lifecycle.go',
  'apps/kira-space/internal/environments/project.go',
  'apps/kira-space/internal/apifiles/order.go',
  'apps/kira-space/internal/bridge/collections.go',
];
const BUTTON_VARIANT_SETS: ReadonlyArray<{ words: readonly string[]; variant: string }> = [
  { words: ['approve', 'accept', 'allow', 'send'], variant: 'dialog-approve' },
  { words: ['deny', 'reject', 'withhold', 'dontSend', 'denyAll'], variant: 'dialog-deny' },
  { words: ['delete', 'remove', 'archive', 'discard', 'force'], variant: 'dialog-danger' },
];
const N17_ALLOW = /<!--\s*conventions-allow N17:[^>]*-->\s*$/;
const TONE_CLASS = /(?:^|[\s:])(?:text|bg|border)-(?:error|ok|warn)(?:[/\s]|$)/;

/** End index (exclusive) of the tag that opens at `from`; quotes may hold `>`. */
function tagEnd(source: string, from: number): number {
  let quote = '';
  for (let i = from; i < source.length; i++) {
    const c = source[i];
    if (quote) {
      if (c === quote) quote = '';
    } else if (c === '"' || c === "'") quote = c;
    else if (c === '>') return i + 1;
  }
  return -1;
}

/** The label's name: the key segment before its role (`a.b.approve.label` gives `approve`). */
function labelName(body: string): string {
  const key = /\bt\(\s*['"]([^'"]+)['"]/.exec(body)?.[1];
  if (key) return key.split('.').slice(-2, -1)[0] ?? '';
  return /\blabels\??\.(\w+)/.exec(body)?.[1] ?? '';
}

function meansWord(name: string, word: string): boolean {
  return name === word || (name.startsWith(word) && /[A-Z]/.test(name[word.length] ?? ''));
}

export function buttonVariantHits(path: string, source: string): Hit[] {
  if (!path.endsWith('.vue')) return [];
  const hits: Hit[] = [];
  for (let at = source.indexOf('<Button'); at !== -1; at = source.indexOf('<Button', at + 1)) {
    if (!/[\s>/]/.test(source[at + 7] ?? '')) continue;
    const end = tagEnd(source, at);
    if (end === -1) continue;
    const tag = source.slice(at, end);
    const variant = /(?:^|\s)variant="(dialog[^"]*)"/.exec(tag)?.[1];
    if (!variant || N17_ALLOW.test(source.slice(0, at))) continue;
    const close = tag.endsWith('/>') ? -1 : source.indexOf('</Button>', end);
    const name = labelName(close === -1 ? '' : source.slice(end, close));
    const line = source.slice(0, at).split('\n').length;
    for (const { words, variant: want } of BUTTON_VARIANT_SETS) {
      if (words.some((w) => meansWord(name, w)) && variant !== want) {
        hits.push({
          rule: 'N17',
          path,
          message: `line ${line}: '${name}' button uses ${variant}, needs ${want}`,
        });
      }
    }
    const klass = /(?:^|\s)class="([^"]*)"/.exec(tag)?.[1] ?? '';
    if (TONE_CLASS.test(klass)) {
      hits.push({
        rule: 'N17',
        path,
        message: `line ${line}: ${variant} button carries a tone class; use a semantic variant`,
      });
    }
  }
  return hits;
}

/** The only raw SQL left in N16's files: SQLite maintenance PRAGMAs with no Postgres analogue. */
const RAW_SQL_ALLOW: ReadonlyArray<{ path: string; contains?: string }> = [];
const SQL_CALL = /\.(Exec|Query|QueryRow|Prepare)(Context)?\(/g;

/** Blanks Go comments, keeping string and rune literals, so a commented call never matches. */
function stripGoComments(src: string): string {
  let out = '';
  let i = 0;
  while (i < src.length) {
    const ch = src[i] ?? '';
    const next = src[i + 1] ?? '';
    if (ch === '/' && next === '/') {
      while (i < src.length && src[i] !== '\n') i++;
    } else if (ch === '/' && next === '*') {
      const end = src.indexOf('*/', i + 2);
      i = end < 0 ? src.length : end + 2;
    } else if (ch === '"' || ch === '`' || ch === "'") {
      let j = i + 1;
      while (j < src.length && src[j] !== ch) j += ch === '`' || src[j] !== '\\' ? 1 : 2;
      out += src.slice(i, j + 1);
      i = j + 1;
    } else {
      out += ch;
      i++;
    }
  }
  return out;
}

/** The text of one call argument starting at `from`, up to its top-level comma or closing paren. */
function goArg(src: string, from: number): { text: string; end: number } {
  let depth = 0;
  let i = from;
  while (i < src.length) {
    const ch = src[i] ?? '';
    if (ch === '"' || ch === '`' || ch === "'") {
      let j = i + 1;
      while (j < src.length && src[j] !== ch) j += ch === '`' || src[j] !== '\\' ? 1 : 2;
      i = j + 1;
      continue;
    }
    if ('([{'.includes(ch)) depth++;
    else if (')]}'.includes(ch)) {
      if (depth === 0) break;
      depth--;
    } else if (ch === ',' && depth === 0) break;
    i++;
  }
  return { text: src.slice(from, i), end: i };
}

export function rawSqlHits(path: string, source: string): Hit[] {
  const src = stripGoComments(source);
  const hits: Hit[] = [];
  const allowed = RAW_SQL_ALLOW.filter((a) => a.path === path);
  if (allowed.some((a) => a.contains === undefined)) return hits;
  const add = (what: string): void => {
    hits.push({
      rule: 'N16',
      path,
      message: `${what}; build the statement with internal/sqlb (docs/architecture/storage.md "Query builder (P553)")`,
    });
  };
  for (const m of src.matchAll(SQL_CALL)) {
    let arg = goArg(src, (m.index ?? 0) + m[0].length);
    if (m[2]) arg = goArg(src, arg.end + 1);
    if (!/["`]/.test(arg.text)) continue;
    if (allowed.some((a) => a.contains !== undefined && arg.text.includes(a.contains))) continue;
    add(`string-literal SQL passed to ${m[1]}${m[2] ?? ''}`);
  }
  if (/\bInterpolate\(/.test(src)) add('Interpolate( inlines bind values into SQL text');
  return hits;
}

function rawSqlFileHits(): Hit[] {
  const paths = [
    ...SQL_DIR_ROOTS.flatMap((root) =>
      readdirSync(join(REPO_ROOT, root))
        .filter((n) => n.endsWith('.go') && !n.endsWith('_test.go'))
        .map((n) => `${root}/${n}`),
    ),
    ...SQL_FILES,
  ];
  return paths.flatMap((p) => rawSqlHits(p, readFileSync(join(REPO_ROOT, p), 'utf8')));
}

const NEUTRAL_TOKENS = [
  '--kira-select',
  '--kira-select-edge',
  '--kira-select-text',
  '--kira-focus',
  '--kira-bg-input',
  '--kira-toggle-on',
  '--kira-toggle-on-edge',
  '--kira-toggle-mark',
  '--kira-toggle-off-edge',
  '--kira-toggle-knob',
  '--kira-progress-fill',
] as const;
// Resolved through var() to a neutral token; checked by name, not hex.
const NEUTRAL_ALIAS_TARGETS = new Set([
  '--kira-fg',
  '--kira-bg-chrome',
  '--kira-bg',
  '--kira-bg-elevated',
  '--kira-select-edge',
]);
const ALIASED_TOKENS = ['--kira-control-edge'] as const;
const NEUTRAL_SPREAD = 12;
const NEUTRAL_READS = new Set<string>([...NEUTRAL_TOKENS, '--kira-fg']);
const TERMINAL_PATH = 'packages/workbench/src/terminal/terminalRenderer.ts';
const BASE_CSS_PATH = 'packages/theme/src/base.css';
const TOKENS_CSS_PATH = 'packages/theme/src/tokens.css';
const BLUE_UTILITY =
  '(?:bg|border|ring|outline|decoration|text|fill|stroke)-(?:focus|primary|info|accent|status-(?:blue|sky)|hue-(?:blue|sky)|task-status-(?:blue|cyan))(?:/\\d+)?(?![\\w-])';
const SELECTION_VARIANT =
  '(?:data-\\[(?:selected|highlighted|state=(?:on|active|checked|open))[^\\]]*\\]|data-(?:selected|highlighted)|aria-(?:selected|current|pressed|checked)|group-data-selected/[\\w-]+):';
const BLUE_BEHIND_VARIANT = new RegExp(`${SELECTION_VARIANT}(?:[\\w-]+:)*${BLUE_UTILITY}`);
const SELECTED_EXPR = /(?:\bselected|\bisSelected|\w+Selected)\b[^'"`\n]*(?:\?|&&)/;
const BLUE_LITERAL = new RegExp(`['"\`][^'"\`]*(?<![\\w-])${BLUE_UTILITY}[^'"\`]*['"\`]`);
// Swatch pickers paint the data colour when checked.
const N18_CLASS_ALLOW = ['packages/theme/src/colour.ts'];
// On-state controls paint the --kira-toggle-* / --kira-progress-fill greys, never --primary.
const ON_STATE_FILES = ['packages/theme/src/components/ui/progress/Progress.vue'];
const BLUE_ON_STATE =
  /(?<![\w-])(?:bg|border|text|ring)-(?:primary|accent|info|focus)(?:-foreground)?(?![\w-])/;
const N18_CLASS_DIRS = [
  'apps/kira-space/frontend/src',
  'apps/kira-space/frontend/mobile',
  'packages/workbench/src',
  'packages/theme/src',
];
const BLUE_REF =
  /var\(--kira-(?:accent|focus|info|status-blue|status-sky|hue-blue|hue-sky|task-status-blue|task-status-cyan)\)/;
const SELECTION_SELECTOR = /selected|highlight|::selection|:checked|is-active/;

function hexSpread(hex: string): number | undefined {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!m) return undefined;
  const ch = [m[1], m[2], m[3]].map((h) => Number.parseInt(h ?? '0', 16));
  return Math.max(...ch) - Math.min(...ch);
}

export function neutralTokenHits(tokensCss: string): Hit[] {
  const hits: Hit[] = [];
  for (const token of NEUTRAL_TOKENS) {
    const value = new RegExp(`${token}:\\s*([^;\\s]+)`).exec(tokensCss)?.[1];
    const spread = value === undefined ? undefined : hexSpread(value);
    if (value === undefined) {
      hits.push({ rule: 'N18', path: TOKENS_CSS_PATH, message: `${token} is missing` });
    } else if (spread === undefined || spread > NEUTRAL_SPREAD) {
      hits.push({
        rule: 'N18',
        path: TOKENS_CSS_PATH,
        message: `${token} is ${value}, not a neutral 6-digit grey`,
      });
    }
  }
  for (const token of ALIASED_TOKENS) {
    const value = new RegExp(`${token}:\\s*([^;]+);`).exec(tokensCss)?.[1]?.trim();
    const ref = /^var\((--[\w-]+)\)$/.exec(value ?? '')?.[1];
    if (value === undefined) {
      hits.push({ rule: 'N18', path: TOKENS_CSS_PATH, message: `${token} is missing` });
    } else if (!ref || !NEUTRAL_ALIAS_TARGETS.has(ref)) {
      hits.push({
        rule: 'N18',
        path: TOKENS_CSS_PATH,
        message: `${token} is ${value}, not an alias of a neutral token`,
      });
    }
  }
  return hits;
}

export function engineThemeHits(terminalTs: string, baseCss: string): Hit[] {
  const hits: Hit[] = [];
  for (const m of terminalTs.matchAll(/(selection\w*Background):\s*(.*)$/gm)) {
    const token = /cssVar\(\s*'(--[\w-]+)'/.exec(m[2] ?? '')?.[1];
    if (token === undefined || !NEUTRAL_READS.has(token)) {
      hits.push({
        rule: 'N18',
        path: TERMINAL_PATH,
        message: `${m[1]} must read a neutral selection token`,
      });
    }
  }
  if (!/::selection\s*\{[^}]*var\(--kira-select-text\)/.test(baseCss)) {
    hits.push({
      rule: 'N18',
      path: BASE_CSS_PATH,
      message: '::selection must use var(--kira-select-text)',
    });
  }
  return hits;
}

export function selectionClassHits(path: string, source: string): Hit[] {
  if (!/\.(?:vue|ts)$/.test(path) || path.endsWith('.spec.ts') || path.includes('/testing/')) {
    return [];
  }
  if (N18_CLASS_ALLOW.some((a) => path.endsWith(a))) return [];
  const hits: Hit[] = [];
  const onState = ON_STATE_FILES.some((f) => path.endsWith(f));
  source.split('\n').forEach((line, i) => {
    const blueOn = onState ? BLUE_ON_STATE.exec(line)?.[0] : undefined;
    if (blueOn) {
      hits.push({
        rule: 'N18',
        path,
        message: `line ${i + 1}: on-state control uses ${blueOn}; use bg-toggle-on, border-toggle-on-edge, text-toggle-mark`,
      });
    }
    const behind = BLUE_BEHIND_VARIANT.exec(line)?.[0];
    const picked = SELECTED_EXPR.test(line) ? BLUE_LITERAL.exec(line)?.[0] : undefined;
    const found = behind ?? picked;
    if (found) {
      hits.push({
        rule: 'N18',
        path,
        message: `line ${i + 1}: blue utility marks selection (${found.trim()}); use select/select-edge`,
      });
    }
  });
  return hits;
}

const BLUE_COLOUR_LITERAL = /#[0-9a-f]{6}\b|#[0-9a-f]{3}\b|rgba?\([^)]*\)/gi;

function isBlueLiteral(literal: string): boolean {
  let r: number;
  let g: number;
  let b: number;
  if (literal.startsWith('#')) {
    const h =
      literal.length === 4 ? [...literal.slice(1)].map((c) => c + c).join('') : literal.slice(1);
    [r, g, b] = [0, 2, 4].map((o) => Number.parseInt(h.slice(o, o + 2), 16)) as [
      number,
      number,
      number,
    ];
  } else {
    const n = (literal.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
    if (n.length < 3) return false;
    [r, g, b] = n as [number, number, number];
  }
  const max = Math.max(r, g, b) / 255;
  const min = Math.min(r, g, b) / 255;
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return false;
  const sat = d / (1 - Math.abs(2 * l - 1));
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  let hue: number;
  if (max === rn) hue = ((gn - bn) / d) % 6;
  else if (max === gn) hue = (bn - rn) / d + 2;
  else hue = (rn - gn) / d + 4;
  hue = (hue * 60 + 360) % 360;
  return sat > 0.25 && hue >= 190 && hue <= 260;
}

export function cssSelectionHits(path: string, source: string): Hit[] {
  if (!path.endsWith('.css')) return [];
  const hits: Hit[] = [];
  const bare = source.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const m of bare.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const selector = (m[1] ?? '').trim();
    if (SELECTION_SELECTOR.test(selector) && BLUE_REF.test(m[2] ?? '')) {
      hits.push({
        rule: 'N18',
        path,
        message: `rule '${selector.slice(0, 60)}' uses a blue token for selection`,
      });
    }
  }
  if (!path.endsWith('/tokens.css')) {
    for (const lit of bare.match(BLUE_COLOUR_LITERAL) ?? []) {
      if (isBlueLiteral(lit)) {
        hits.push({ rule: 'N18', path, message: `blue colour literal ${lit} outside tokens.css` });
      }
    }
  }
  return hits;
}

function selectionHits(): Hit[] {
  const read = (p: string) => readFileSync(join(REPO_ROOT, p), 'utf8');
  const hits = [
    ...neutralTokenHits(read(TOKENS_CSS_PATH)),
    ...engineThemeHits(read(TERMINAL_PATH), read(BASE_CSS_PATH)),
  ];
  for (const root of N18_CLASS_DIRS) {
    for (const path of walk(root)) {
      if (!/\.(?:vue|ts|css)$/.test(path)) continue;
      const source = read(path);
      hits.push(...selectionClassHits(path, source), ...cssSelectionHits(path, source));
    }
  }
  return hits;
}

/** N20: a `<style>` block needs a `Kept CSS:` reason. */
export function styleBlockHits(path: string, source: string): Hit[] {
  if (!/\.(?:vue|astro)$/.test(path)) return [];
  const hits: Hit[] = [];
  const blocks = /^<style\b[^>]*>([\s\S]*?)^<\/style>/gm;
  for (const m of source.matchAll(blocks)) {
    const body = (m[1] ?? '').replace(/^\s*@reference\s+[^\n]*\n/, '');
    if (!/^\s*\/\*\s*Kept CSS:/.test(body)) {
      hits.push({
        rule: 'N20',
        path,
        message: 'style block without a Kept CSS reason; use Tailwind utilities',
      });
    }
  }
  const template = source
    .replace(/^---[\s\S]*?^---/m, '')
    .replace(blocks, '')
    .replace(/<script\b[\s\S]*?<\/script>/g, '');
  if (/(?<![:\w-])style="/.test(template)) {
    hits.push({ rule: 'N20', path, message: 'static style attribute; use Tailwind classes' });
  }
  return hits;
}

export function cssFileHits(tracked: readonly string[]): Hit[] {
  return tracked
    .filter((p) => p.endsWith('.css') && !p.startsWith('docs/') && !(p in CSS_FILES_OK))
    .map((path) => ({
      rule: 'N20' as const,
      path,
      message: 'new CSS file; use Tailwind utilities or add it to CSS_FILES_OK with a reason',
    }));
}

function styleHits(): Hit[] {
  const hits: Hit[] = [];
  for (const root of STYLE_ROOTS) {
    for (const path of walk(root)) {
      if (!/\.(?:vue|astro)$/.test(path)) continue;
      hits.push(...styleBlockHits(path, readFileSync(join(REPO_ROOT, path), 'utf8')));
    }
  }
  const listed = Bun.spawnSync(['git', 'ls-files', '-z', '--', '*.css'], { cwd: REPO_ROOT });
  hits.push(...cssFileHits(new TextDecoder().decode(listed.stdout).split('\0').filter(Boolean)));
  return hits;
}

const N21_SKIP: readonly RegExp[] = [
  /^docs\//,
  /^\.claude\//,
  /^site\/src\/content\//,
  /(^|\/)testdata\//,
  /(^|\/)node_modules\//,
  /^apps\/kira-space\/internal\/page\/wire\//,
  /^internal\/kiraschema\/kiraschema_gen\.go$/,
  /^packages\/shared\/protocol\/wire(\/|\.ts$)/,
  /^packages\/git-ipc\/src\/generated\//,
  /^apps\/kira-space-gpui\/crates\/kira-wire\/src\/generated\//,
  /^packages\/theme\/src\/components\/ui\//,
  /\.fixture\.ts$/,
  /\.d\.ts$/,
  /^apps\/kira-space-gpui\/crates\/kira-svc-agents\/src\/opencode\/plugin\.js$/,
  /^apps\/kira-space\/tests\/unit\/support\/fixtures\/ade-v2-mockup-logic\.js$/,
  /^scripts\/check-conventions\.spec\.ts$/,
];
const N21_EXT = /\.(?:go|rs|tsx?|mts|m?js|vue|css|astro|sh|ya?ml|sql)$|^\.githooks\//;
const N21_ALLOW = /conventions-allow N21:/;
const N21_PATTERNS: readonly [RegExp, string][] = [
  [/\bP\d{2,4}[a-z]?\b/, 'phase id in a comment: say why, not when'],
  [/§(?<!\.md\s*§)/, 'plan section mark in a comment'],
  [/\biter(?:ation)?\s?\d\b/, 'plan iteration in a comment'],
  [/\b[CGM]\d{1,2}\s+(?:D|F)\d{1,2}\b/, 'plan decision id in a comment'],
  [/\b(?:[IT]\d|OQ)-\d{1,3}\b/, 'review or decision id in a comment'],
  [/docs\/v\d+\.\d+\.\d+\/|\bplans\/P\d/, 'pointer to a chapter plan (deleted at close)'],
];

/** N21: comment text of a line, or null when the line holds no comment. */
export function commentText(path: string, line: string): string | null {
  const hash = /\.(?:sh|ya?ml)$|^\.githooks\//.test(path);
  if (hash) {
    if (/^\s*#(?!!)/.test(line)) return line;
    const i = line.indexOf(' # ');
    return i >= 0 ? line.slice(i) : null;
  }
  if (/\.sql$/.test(path)) {
    if (/^\s*--/.test(line)) return line;
    const i = line.indexOf(' -- ');
    return i >= 0 ? line.slice(i) : null;
  }
  if (/^\s*(?:\/\/|\/\*|\*|<!--)/.test(line)) return line;
  const m = / \/\/| \/\*|<!--/.exec(line);
  return m ? line.slice(m.index) : null;
}

export function historyCommentHits(path: string, source: string): Hit[] {
  const hits: Hit[] = [];
  const lines = source.split('\n');
  lines.forEach((line, i) => {
    const text = commentText(path, line);
    if (text === null) return;
    if (N21_ALLOW.test(text) || (i > 0 && N21_ALLOW.test(commentText(path, lines[i - 1]) ?? '')))
      return;
    for (const [re, message] of N21_PATTERNS) {
      if (!re.test(text)) continue;
      hits.push({ rule: 'N21', path: `${path}:${i + 1}`, message });
    }
  });
  return hits;
}

const N22_ALLOW = /conventions-allow N22:/;
const N22_OPEN = /^\s*(?:\/\/+|\/\*+|<!--|#(?!!))\s?/;
const N22_DIRECTIVE =
  /^\s*(?:go:|nolint|eslint|biome-ignore|@ts-|shellcheck|\+build|#?region|#?endregion|#__PURE__|@__)/;
const N22_DANGLE =
  /(?<![\w.-])(?:the|a|an|and|or|but|of|with|than|that|which|whose|because|while|unless|if|when|via)$/i;

/** N22: index of a trailing comment marker outside quotes, or -1. */
function trailingCommentAt(path: string, line: string): number {
  const hash = /\.(?:sh|ya?ml)$|^\.githooks\//.test(path);
  const re = hash ? / # /g : / \/\/| \/\*|[ ]<!--/g;
  for (let m = re.exec(line); m; m = re.exec(line)) {
    const before = line.slice(0, m.index);
    // `'` marks a lifetime in Rust, so only `"` quotes there.
    const quotes = path.endsWith('.rs') ? ['"'] : ['"', "'", '`'];
    if (quotes.every((q) => (before.split(q).length - 1) % 2 === 0)) return m.index;
  }
  return -1;
}

function stripComment(text: string): string {
  return text
    .replace(N22_OPEN, '')
    .replace(/(?:\*\/|-->)[,;)\s]*$/, '')
    .trimEnd();
}

function bracketsBroken(body: string): string | null {
  let b = body
    .replace(/`[^`]*`/g, '')
    .replace(/'[^'\s]*'|"[^"]*"/g, '')
    .replace(/https?:\/\/\S+/g, '')
    .replace(/[[(][^[\]()]*,[^[\]()]*[\])]/g, '')
    .replace(/\\x1b\[\S*/g, '')
    .replace(/\{\{[^{}]*\}\}/g, '')
    .replace(/\$\$\{/g, '');
  for (let i = 0; i < 3; i++) b = b.replace(/\{[^{}]*\}/g, '');
  for (const [o, c] of [
    ['(', ')'],
    ['[', ']'],
    ['{', '}'],
  ] as const) {
    const opens = b.split(o).length - 1;
    let closes = b.split(c).length - 1;
    if (o === '(' && closes > opens)
      closes -= (b.match(/(?:^|\s)(?:\d{1,2}|[a-z])\)/g) ?? []).length;
    if (opens !== closes)
      return 'unmatched bracket in a comment: finish the sentence or backtick the literal';
  }
  return null;
}

/** N22: classify a line as comment-only, trailing comment or none; flushes a block it ends. */
function classifyComment(
  path: string,
  line: string,
  inBlock: boolean,
  flushPrev: (() => void) | null,
): { text: string | null; own: boolean; open: boolean } {
  const hash = /\.(?:sh|ya?ml)$|^\.githooks\//.test(path);
  const opensBlock = (t: string): boolean => /^\s*(?:\/\*|<!--)/.test(t) && !/\*\/|-->/.test(t);
  if (inBlock) {
    const end = /\*\/|-->/.exec(line);
    const body = end ? line.slice(0, end.index) : line;
    return { text: body.replace(/^\s*\*?\s?/, '').trimEnd(), own: true, open: !end };
  }
  if (hash ? /^\s*#(?!!)/.test(line) : /^\s*(?:\/\/|\/\*|<!--)/.test(line))
    return { text: stripComment(line), own: true, open: opensBlock(line) };
  const at = trailingCommentAt(path, line);
  if (at < 0) return { text: null, own: false, open: false };
  flushPrev?.();
  const raw = line.slice(at).trimStart();
  return { text: stripComment(raw), own: false, open: opensBlock(raw) };
}

export function brokenCommentHits(path: string, source: string): Hit[] {
  const hits: Hit[] = [];
  const lines = source.split('\n');
  let parts: string[] = [];
  let first = 0;
  let allowed = false;
  let inBlock = false;
  const flush = (): void => {
    const body = parts.filter(Boolean).join(' ');
    const last = parts.filter((p) => p.trim()).at(-1) ?? '';
    const skip = !body || N22_DIRECTIVE.test(body) || allowed;
    const where = `${path}:${first + 1}`;
    if (!skip) {
      const bracket = bracketsBroken(body);
      if (bracket) hits.push({ rule: 'N22', path: where, message: bracket });
      if (!/--+$|^[-=*\s]*$/.test(last) && (/[,(]$|\s-$/.test(last) || N22_DANGLE.test(last)))
        hits.push({ rule: 'N22', path: where, message: 'comment ends mid-sentence' });
    }
    parts = [];
  };
  lines.forEach((line, i) => {
    const c = classifyComment(path, line, inBlock, parts.length > 0 ? flush : null);
    inBlock = c.open;
    const { text } = c;
    if (text === null) {
      if (parts.length > 0) flush();
      return;
    }
    if (parts.length === 0) {
      first = i;
      allowed =
        N22_ALLOW.test(line) ||
        (i > 0 && N22_ALLOW.test(lines[i - 1]) && /^\s*(?:\/\/|\/\*|\*|#|<!--)/.test(lines[i - 1]));
    }
    parts.push(text);
  });
  if (parts.length > 0) flush();
  return hits;
}

const N23_ALLOW = /conventions-allow N23:/;
const N23_DIRECTIVE = /^\s*(?:conventions-allow|kira-install-contract)/;

function tabbedWidth(line: string): number {
  let col = 0;
  for (const ch of line) col += ch === '\t' ? 4 - (col % 4) : 1;
  return col;
}

/** Rust files with an over-long comment line still to rewrap. An entry only ever leaves. */
export const N23_RUST_PENDING: readonly string[] = [];

export function pendingWideCommentHits(
  path: string,
  source: string,
  pending: readonly string[] = N23_RUST_PENDING,
): Hit[] {
  const hits = wideCommentHits(path, source);
  if (!pending.includes(path)) return hits;
  return hits.length > 0
    ? []
    : [{ rule: 'N23', path, message: 'no longer needs its N23_RUST_PENDING entry; remove it' }];
}

/** N23: comment-only lines over 100 columns; a trailing comment's width is set by its code. */
export function wideCommentHits(path: string, source: string): Hit[] {
  const hits: Hit[] = [];
  const lines = source.split('\n');
  const sql = path.endsWith('.sql');
  const cgo = path.endsWith('.go') && /^import "C"$/m.test(source);
  const bodies: (string | null)[] = [];
  let inBlock = false;
  for (const line of lines) {
    if (sql) {
      bodies.push(/^\s*--/.test(line) ? line.replace(/^\s*--+\s?/, '') : null);
      continue;
    }
    const c = classifyComment(path, line, inBlock, null);
    const codeAfter = !inBlock && line.includes('*/') && !/\*\/\s*$/.test(line);
    const cgoC = cgo && (inBlock || c.open);
    inBlock = c.open;
    bodies.push(c.own && !codeAfter && !cgoC ? c.text : null);
  }
  lines.forEach((line, i) => {
    const body = bodies[i];
    if (body === null || line.length <= 25 || tabbedWidth(line) <= 100) return;
    if (/https?:\/\//.test(line) || body.split(/\s+/).filter(Boolean).length <= 1) return;
    if (N22_DIRECTIVE.test(body) || N23_DIRECTIVE.test(body)) return;
    if (N23_ALLOW.test(line) || (i > 0 && bodies[i - 1] !== null && N23_ALLOW.test(lines[i - 1])))
      return;
    hits.push({
      rule: 'N23',
      path: `${path}:${i + 1}`,
      message: 'comment line over 100 columns: rewrap',
    });
  });
  return hits;
}

const N24_PATH = /^apps\/[^/]+\/tests\/claude\/.+\.go$/;
const N24_DECL_PATH = 'apps/kira-space/tests/claude/helpers_test.go';
const N24_MODEL = /\b(?:haiku|sonnet|opus)\b|claude-(?:haiku|sonnet|opus)/;

/** N24: model literals in strings of the real claude test module, bar the declaration. */
export function modelLiteralHits(path: string, source: string): Hit[] {
  if (!N24_PATH.test(path)) return [];
  const src = stripGoComments(source);
  const hits: Hit[] = [];
  let i = 0;
  while (i < src.length) {
    const ch = src[i] ?? '';
    if (ch !== '"' && ch !== '`' && ch !== "'") {
      i++;
      continue;
    }
    let j = i + 1;
    while (j < src.length && src[j] !== ch) j += ch === '`' || src[j] !== '\\' ? 1 : 2;
    const text = src.slice(i + 1, j);
    const declared = /\bclaudeModel\s*=\s*$/.test(src.slice(Math.max(0, i - 40), i));
    if (ch !== "'" && N24_MODEL.test(text) && !(declared && path === N24_DECL_PATH)) {
      hits.push({
        rule: 'N24',
        path: `${path}:${src.slice(0, i).split('\n').length}`,
        message: `model literal "${text}"; use claudeModel (helpers_test.go)`,
      });
    }
    i = j + 1;
  }
  return hits;
}

/** Exact lines in otherwise guarded files; each is an owner rule pass-through or a reminder. */
const AGENT_BLOCK_LINE_ALLOW: ReadonlyArray<{ path: string; line: RegExp; reason: string }> = [];
const N25_DENIAL_FUNC = /Den(?:y|ies|ial)|Disallow/;
const N25_FUNC = /^func (?:\([^)]*\)\s*)?(\w+)\(/;
const N25_TOOL_LITERAL = /"(?:Bash|Edit|Write|NotebookEdit|Read|WebFetch|WebSearch)"/;
const N25_PATH = /^(?:apps|internal)\/.+\.go$/;
const N25_SKIP = /_test\.go$|(?:^|\/)tests\/|(?:^|\/)testdata\//;
const N25_SANDBOX_LITERAL =
  /\bagentsandbox\.(?:Input\{|Access(?:Write|Read)\b)|\badewire\.LaunchSandbox\{|\.WriteSandbox\(\)/;
const N25_PATTERNS: readonly [RegExp, string, RegExp?][] = [
  [/\bDisallowedTools\s*(?::|=(?!=))/, 'writes a disallowed-tools list'],
  [/\.Deny\s*=(?!=)|\bDeny:\s/, 'writes a deny list'],
  [
    /"--(?:disallowedTools|permission-mode|permission-prompts)"|"(?:defaultMode|permissionDecision)"/,
    'block flag or key',
  ],
  [/"behavior"\s*:\s*"deny"|"decision"\s*:\s*"block"/, 'refusing hook answer'],
  [
    /(?:[Dd]isallowed|[Dd]eny)\b.*"(?:(?:Bash|Edit|Write|NotebookEdit|WebFetch|WebSearch|Read)\(|mcp__[\w-]+")/,
    'deny tool rule literal',
  ],
  [/"--(?:disallowed-tools|tools)"/, 'block flag or key'],
  [
    /"(?:Bash|Edit|Write|NotebookEdit|Read|WebFetch|WebSearch|mcp__[\w-]*)\([^"]*"\s*\+/,
    'tool rule built by concat',
  ],
  [N25_SANDBOX_LITERAL, 'hard-coded sandbox'],
];

const N25_RUST =
  /^apps\/kira-space-gpui\/crates\/(?:kira-svc-(?:agents|agentcfg|agenthooks|agentmcp|agentport|sandbox|scripts|scriptruns|settings|terminal|runner)|kira-runner[\w-]*|kira-assembly|kira-ade)\/src\//;
const N25_RUST_TEST = /\/tests(?:\.rs$|\/)/;
/** Not the sandbox crate itself, which builds the policy of the owner's choice. */
const N25_RUST_SANDBOX_OWNER = /\/kira-svc-sandbox\/src\//;
const N25_RUST_FUNC = /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:(?:const|async|unsafe)\s+)*fn\s+(\w+)/;
const N25_RUST_DENIAL_FUNC = /den(?:y|ies|ial)|disallow/i;
/** A value or a mutation of the field, not its type declaration. */
const N25_RUST_WRITE = String.raw`\s*(?:=(?!=)|:(?!:)(?!\s*(?:&\s*(?:'\w+\s+)?)?(?:Vec<|Option<|BTreeSet<|HashSet<|String\b|str\b|\[))|\.(?:push|extend|extend_from_slice|insert|append)\b)`;
const N25_RUST_PATTERNS: readonly [RegExp, string, RegExp?][] = [
  [
    new RegExp(String.raw`\b\w*disallowed\w*${N25_RUST_WRITE}|^\s*disallowed\w*,\s*$`),
    'writes a disallowed-tools list',
  ],
  [
    new RegExp(String.raw`\b(?:deny|denies)${N25_RUST_WRITE}|^\s*(?:deny|denies),\s*$`),
    'writes a deny list',
  ],
  [/"deny"|\\"deny\\"/, 'deny rule entry or refusing answer'],
  [/"decision"\s*:\s*"block"/, 'refusing hook answer'],
  [
    /--(?:disallowedTools|disallowed-tools|permission-mode|permission-prompts|tools)(?![\w-])|"(?:defaultMode|permissionDecision)"/,
    'block flag or key',
  ],
  [
    new RegExp(
      String.raw`\b(?:default_mode|permission_mode)${N25_RUST_WRITE}|^\s*(?:default_mode|permission_mode),\s*$`,
    ),
    'writes a permission mode',
  ],
  [/\btools\s*[:=]\s*Some\(|\bisolated\s*[:=]\s*true\b/, 'narrows the tools of a run'],
  [/"(?:Bash|Edit|Write|NotebookEdit|Read|WebFetch|WebSearch)\([^"]*"/, 'tool rule literal'],
  [
    /(?<!\b(?:struct|impl|for|enum) )\b(?:PolicyInput|LaunchSandbox|SandboxDenyInput|Owner)\s*\{|\bAccess::(?:Read|Write)\b/,
    'hard-coded sandbox',
    N25_RUST_SANDBOX_OWNER,
  ],
];

/** Whole trimmed lines, each an owner choice passed through or a read of an owner file. */
export const N25_RUST_LINE_ALLOW: ReadonlyArray<{
  path: string;
  lines: readonly string[];
  reason: string;
}> = [
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agents/src/claude/args.rs',
    lines: ['words.extend(["--permission-prompts", "none"].map(str::to_owned));'],
    reason: 'headless run of an owner smart script asks nobody, refuses nothing',
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agents/src/claude/args.rs',
    lines: [
      'words.extend(["--tools".to_owned(), quote(&tools.join(","))]);',
      '("--disallowedTools", &spec.disallowed_tools),',
      'word("--disallowedTools");',
    ],
    reason: "renders the spec's own tool lists",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agents/src/claude/settings.rs',
    lines: [
      '#[serde(rename = "defaultMode", skip_serializing_if = "String::is_empty")]',
      'let default_mode = section.permission_mode.unwrap_or_default();',
      'deny: settings.deny.clone(),',
      'default_mode,',
    ],
    reason: "renders the owner's settings.yaml permissions",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agents/src/claude/hooks/decode.rs',
    lines: ['json!({"decision": "block", "reason": text})'],
    reason: 'Stop hands the owner-enabled stop gate text once',
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agents/src/mcp.rs',
    lines: ['let narrow = |pattern: &String| format!("Bash({pattern})");'],
    reason: 'allow rule of an owner smart script',
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agents/src/sandbox.rs',
    lines: [
      'format!("Edit(/{pattern})")',
      'out.extend(["Edit", "Write", "NotebookEdit"].map(str::to_owned));',
      'out.extend(["WebFetch", "WebSearch"].map(str::to_owned));',
      'out.push(format!("Read(/{}/**)", name.display()));',
      'out.push(format!("Read(/{})", name.display()));',
    ],
    reason: "tool denials of the owner's sandbox choice (read only, network off, harden)",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agents/src/opencode/args.rs',
    lines: ['match translate_rules(&spec.disallowed_tools, "deny") {'],
    reason: 'renderer of the spec field',
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agents/src/opencode/rules.rs',
    lines: [
      '.any(|(pattern, action)| action == "deny" && deny_covers(pattern, &rule.0))',
      'merge_rules(&mut allow, translate_rules(&spec.disallowed_tools, "deny")?);',
      '.or_insert_with(|| RuleSet::all("deny"));',
      'set.0.insert(0, (ANY.to_owned(), "deny".to_owned()));',
      'rules.insert("doom_loop".to_owned(), RuleSet::all("deny"));',
      'let mut dirs = RuleSet::all("deny");',
    ],
    reason:
      'renderer of the spec field and the permission doc of an isolated smart script, narrowed by the script file',
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agents/src/opencode/settings.rs',
    lines: ['merge_rules(&mut rules, translate_rules(deny, "deny")?);'],
    reason: "renders the owner's settings.yaml deny list",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agents/src/opencode/port.rs',
    lines: [
      'Some(prefix) => format!("Bash({prefix}:*)"),',
      'None => format!("Bash({pattern})"),',
      '(Some(name), "deny") => out.deny.push(name),',
    ],
    reason: "translates the owner's own rules on import",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agentcfg/src/build.rs',
    lines: ['deny: self.permissions.deny.clone(),'],
    reason: "carries the owner's settings.yaml",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agentport/src/claude_export.rs',
    lines: [
      '#[serde(rename = "defaultMode")]',
      'edit.set(&["permissions", "defaultMode"], &mode)',
      'for (key, entries) in [("allow", &permissions.allow), ("deny", &permissions.deny)] {',
    ],
    reason: "writes the owner's own config files",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agentport/src/claude_import.rs',
    lines: ['#[serde(rename = "defaultMode")]', 'self.permission("deny", &entry);'],
    reason: "reads the owner's own config files",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-agentport/src/opencode_import.rs',
    lines: ['self.permission("deny", entry);'],
    reason: "reads the owner's own config files",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-sandbox/src/launch.rs',
    lines: [
      'let disallowed = runtime.provider.as_ref().map_or_else(Vec::new, |agent| {',
      'disallowed,',
    ],
    reason: "tool denials of the owner's sandbox choice",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-sandbox/src/enforcer.rs',
    lines: ['disallowed: flags.disallowed,'],
    reason: 'passes those denials on',
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-sandbox/src/testkit.rs',
    lines: ['disallowed: flags.disallowed,'],
    reason: 'test support, passes those denials on',
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-sandbox/src/profile.rs',
    lines: [
      '"deny",',
      'let mut deny = Vec::new();',
      'deny.push(subpath(&text(&dir)?));',
      'deny.push(literal(&text(&file)?));',
      'out.rule("deny", "file-read-data", &deny_read);',
      'out.rule("deny", "file-read-data", &deny);',
      'out.rule("deny", "file-write*", &literals(&policy.deny_write));',
      'out.rule("deny", "network-outbound", &docker_sockets(home));',
      'out.rule("deny", "file-write*", &protect);',
      'out.rule("deny", "file-write-unlink", &anchors);',
    ],
    reason: "Seatbelt profile of the owner's sandbox choice",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-scriptruns/src/smart.rs',
    lines: ['isolated: true,', 'tools: Some(planned.preview.tools.clone()),'],
    reason: 'owner smart script run with the tools the owner ticked',
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-scripts/src/file.rs',
    lines: ['tools: Some(smart.tools.clone()),'],
    reason: "writes the owner's tool choice to the script file",
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-settings/src/validate.rs',
    lines: ['matches!(v, "allow" | "ask" | "deny")'],
    reason: 'values the owner may store',
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-svc-settings/src/read.rs',
    lines: ['into.exec_unknown = "deny".to_owned();'],
    reason: 'unreadable stored value fails closed',
  },
  {
    path: 'apps/kira-space-gpui/crates/kira-ade/src/launch.rs',
    lines: [
      'let sandbox = LaunchSandbox {',
      'let next = LaunchSandbox {',
      'let hardened = LaunchSandbox {',
    ],
    reason: "launch menu sends the owner's sandbox choice",
  },
];

function rustAgentBlockHits(path: string, source: string): Hit[] {
  if (!N25_RUST.test(path) || N25_RUST_TEST.test(path)) return [];
  const allow = new Set(N25_RUST_LINE_ALLOW.filter((a) => a.path === path).flatMap((a) => a.lines));
  const code = source.split(/^#\[cfg\(test\)\]\s*\nmod \w+ \{/m, 1)[0] ?? '';
  let inDenial = false;
  return code.split('\n').flatMap((line, i) => {
    if (/^\s*\/\//.test(line)) return [];
    const fn = N25_RUST_FUNC.exec(line);
    if (fn) inDenial = N25_RUST_DENIAL_FUNC.test(fn[1] ?? '');
    const found =
      N25_RUST_PATTERNS.find(([re, , skip]) => re.test(line) && !skip?.test(path))?.[1] ??
      (inDenial && N25_TOOL_LITERAL.test(line) ? 'denial literal slice' : undefined);
    if (!found || allow.has(line.trim())) return [];
    return [agentBlockHit(`${path}:${i + 1}`, found)];
  });
}

function agentBlockHit(where: string, label: string): Hit {
  return {
    rule: 'N25',
    path: where,
    message: `Kira never blocks agent tools (${label}). Owner rule: agents may use any tool the owner did not deny (docs/architecture/agents.md "Kira never blocks agent tools"). Owner-set rules come from settings.yaml, the owner's config files or a sandbox block.`,
  };
}

/** N25: Kira-originated blocks on agent tools. */
export function agentBlockHits(path: string, source: string): Hit[] {
  if (path.endsWith('.rs')) return rustAgentBlockHits(path, source);
  if (!N25_PATH.test(path) || N25_SKIP.test(path)) return [];
  const lineAllow = AGENT_BLOCK_LINE_ALLOW.filter((a) => a.path === path);
  const hits: Hit[] = [];
  let inDenial = false;
  stripGoComments(source)
    .split('\n')
    .forEach((line, i) => {
      const fn = N25_FUNC.exec(line);
      if (fn) inDenial = N25_DENIAL_FUNC.test(fn[1] ?? '');
      const found: readonly [RegExp, string, RegExp?] | undefined =
        N25_PATTERNS.find(([re, , scope]) => re.test(line) && (!scope || scope.test(path))) ??
        (inDenial && N25_TOOL_LITERAL.test(line)
          ? [N25_TOOL_LITERAL, 'denial literal slice']
          : undefined);
      if (!found || lineAllow.some((a) => a.line.test(line))) return;
      hits.push(agentBlockHit(`${path}:${i + 1}`, found[1]));
    });
  return hits;
}

const N25_OWNER_RUST = /^apps\/kira-space-gpui\/crates\/(?:kira-core|kira-svc-settings)\/src\//;
/** The one fail-closed write: a stored value that cannot be read. */
const N25_OWNER_LINE_ALLOW: ReadonlySet<string> = new Set([
  'apps/kira-space-gpui/crates/kira-svc-settings/src/read.rs:into.exec_unknown = "deny".to_owned();',
]);

const OWNER_SETTING_RULES: ReadonlyArray<{
  path: RegExp;
  re: RegExp;
  label: string;
}> = [
  {
    path: /(?:^|\/)internal\/execcmd\//,
    re: /\bDefaults:\s*Levels\{[^}]*\b(?:Ask|Deny)\b/,
    label: 'exec default asks or denies',
  },
  {
    path: /(?:^|\/)internal\/execcmd\//,
    re: /\bPrompt\s*=\s*true\b|\bPrompt:\s*true\b/,
    label: 'forced exec prompt',
  },
  {
    path: /(?:^|\/)internal\/dbmcp\//,
    re: /\br\.ask\([^,]+,\s*true\b/,
    label: 'forced exec prompt',
  },
  {
    path: /(?:^|\/)internal\/storage\//,
    re: /ExecUnknown\s*[:=]\s*string\(execcmd\.(?:Ask|Deny)\)/,
    label: 'exec unknown default asks or denies',
  },
  {
    path: N25_OWNER_RUST,
    re: /\bexec_unknown\s*[:=]\s*"(?:ask|deny)"/,
    label: 'exec unknown default asks or denies',
  },
  {
    path: N25_OWNER_RUST,
    re: /\bstop_gate\s*[:=]\s*true\b/,
    label: 'stop gate on without the owner',
  },
];
/** N25: Kira adds no gate the owner did not set (stop answer, exec defaults, forced prompts). */
export function ownerSettingHits(path: string, source: string): Hit[] {
  const rust = N25_OWNER_RUST.test(path);
  if ((!rust && !N25_PATH.test(path)) || N25_SKIP.test(path)) return [];
  if (rust && N25_RUST_TEST.test(path)) return [];
  const hits: Hit[] = [];
  const src = rust
    ? (source.split(/^#\[cfg\(test\)\]\s*\nmod \w+ \{/m, 1)[0] ?? '')
    : stripGoComments(source);
  const push = (where: string, label: string) =>
    hits.push({
      rule: 'N25',
      path: where,
      message: `Kira adds no rule the owner did not set (${label}). Owner settings gate it (docs/architecture/agents.md "Kira never blocks agent tools").`,
    });
  src.split('\n').forEach((line, i) => {
    for (const r of OWNER_SETTING_RULES) {
      if (!r.path.test(path) || !r.re.test(line)) continue;
      if (rust && N25_OWNER_LINE_ALLOW.has(`${path}:${line.trim()}`)) continue;
      push(`${path}:${i + 1}`, r.label);
    }
  });
  return hits;
}

const N26_RUST = /^apps\/kira-space-gpui\/.+\.rs$/;
/** The hook module and the test hosts, which may know a test drives them. */
const N26_HOOK_OWNERS =
  /^apps\/kira-space-gpui\/(?:crates\/kira-ui\/src\/mark(?:\.rs|\/.+)|crates\/kira-testhost\/.+)$/;
const N26_UNDER_TEST =
  /\bfeature\s*=\s*"(?:[\w-]*hook|test-support)"|\bhook::enabled\b|\bhook_enabled\b|\bKIRA_[A-Z0-9_]*HOOK\b|\bdata-testid\b/;
const N26_SPEC = /^apps\/kira-space\/tests\/ui\/.+\.spec\.ts$/;
const N26_DRIVER = /\bgpui\b|\bKIRA_(?:UI_)?DRIVER\b|\bdriver\w*\s*[!=]==?\s*['"]web['"]/i;

const N32_RUST =
  /^apps\/kira-space-gpui\/crates\/(?:kira-svc-[^/]+|kira-assembly|kira-config)\/src\//;
const N32_FILES =
  /\bstd::fs::\w|\buse\s+std::(?:fs\b|\{[^}]*\bfs\b)|\bFile::(?:open|create)\w*\s*\(|\bflock\s*\(/;
/** Each with its reason. */
const N32_ALLOW: ReadonlySet<string> = new Set([
  // The mode of a database file SQLite itself creates.
  'apps/kira-space-gpui/crates/kira-svc-store/src/open.rs',
]);

export function rustFileAccessHits(path: string, source: string): Hit[] {
  if (!N32_RUST.test(path) || N32_ALLOW.has(path) || /\/tests(?:\.rs$|\/)/.test(path)) return [];
  const code = source.split(/^#\[cfg\(test\)\]\s*\nmod \w+ \{/m, 1)[0] ?? '';
  return code.split('\n').flatMap((line, i) =>
    /^\s*\/\//.test(line) || !N32_FILES.test(line)
      ? []
      : [
          {
            rule: 'N32',
            path: `${path}:${i + 1}`,
            message: 'file access of the Rust backend goes through kira-files',
          },
        ],
  );
}

const N33_RUST = /^apps\/kira-space-gpui\/crates\/kira-svc-docker\/src\//;
const N33_TLS = /\/engine\/tls\.rs$/;
const N33_ANY = /config\.json|\bDockerCredentials\b|\bconnect_with_(?!custom_transport\b)\w+/;
const N33_PEM = /\bPemObject\b|\bpem::|\brustls_pemfile\b|\b\w*pem_(?:file|slice|reader)\w*/;
const N33_PEM_NOT_PATH = /\b\w*pem_(?:slice|reader)\w*|\brustls_pemfile\b/;

export function dockerCredentialHits(path: string, source: string): Hit[] {
  if (!N33_RUST.test(path)) return [];
  const pem = N33_TLS.test(path) ? N33_PEM_NOT_PATH : N33_PEM;
  return source.split('\n').flatMap((line, i) =>
    /^\s*\/\//.test(line) || !(N33_ANY.test(line) || pem.test(line))
      ? []
      : [
          {
            rule: 'N33',
            path: `${path}:${i + 1}`,
            message: 'the docker CLI owns its credentials; only engine/tls.rs reads PEM, by path',
          },
        ],
  );
}

const N34_RUST =
  /^apps\/kira-space-gpui\/crates\/kira-svc-(?:agents|agentcfg|agenthooks|agentmcp|agentport|sandbox)\/src\//;
// Writes Kira's own bearer into the MCP config it makes for an agent.
const N34_OWN_BEARER = /\/kira-svc-agentmcp\/src\//;
const N34_SANDBOX = /\/sandbox\.rs$/;
const N34_SNIPPET = /\/kira-svc-agents\/src\/opencode\/install\.rs$/;
const N34_PLACEHOLDER = /<token\b[^"]*>/;
// The hook shim posts to Kira's own endpoint with the token Kira gave the session. Only this whole
// quoted value: another variable, scheme or trailing text stays a hit.
const N34_HOOK_HEADER = /"Authorization: Bearer \$KIRA_AGENT_HOOK_TOKEN"/g;
const N34_FILES = /\.claude\.json|\bauth\.json|\.local\/share\/opencode|\bopencode\.json\b/;
const N34_COMMANDS =
  /OPENCODE_AUTH_CONTENT|\bmcp get\b|"mcp",\s*"get"|\bopencode (?:auth|providers)\b|(?:\barg\(|\bargs\b|\bargv\b|\[)[^;\n]*"(?:auth|providers)"/;
const N34_READS = /\bkira_files\b|\.read\(|\.open\(|\bstd::fs\b/;
const N34_PORT = /\/kira-svc-agentport\/src\//;
const N34_PORT_TARGETS = /\/kira-svc-agentport\/src\/targets\.rs$/;
const N34_PORT_TARGET_NAMES = /\.claude\.json|\bopencode\.json\b/g;
const N34_PORT_IMPORT = /\/kira-svc-agentport\/src\/claude_import\.rs$/;
// The keys an import skips unread: one list of plain names, nothing else in it.
const N34_PORT_LOGIN_KEYS =
  /^(?:pub(?:\(crate\))? )?const LOGIN_KEYS\b[^=\n]*=\s*&?\[(?:\s*"\w+",?)*\s*\];/m;
const N34_PORT_BANS = /\.credentials\.json|\bapiKeyHelper\b/;

export function agentCredentialHits(path: string, source: string): Hit[] {
  if (!N34_RUST.test(path) || /\/tests(?:\.rs$|\/)/.test(path)) return [];
  let code = source.split(/^#\[cfg\(test\)\]\s*\nmod \w+ \{/m, 1)[0] ?? '';
  if (N34_PORT_IMPORT.test(path)) {
    // Line numbers stay.
    code = code.replace(N34_PORT_LOGIN_KEYS, (list) => list.replace(/[^\n]/g, ''));
  }
  const port = N34_PORT.test(path);
  const sandbox = !port && N34_SANDBOX.test(path);
  return code.split('\n').flatMap((line, i) => {
    if (/^\s*\/\//.test(line)) return [];
    const header =
      (port ? line : line.replace(N34_HOOK_HEADER, '')).includes('Authorization') &&
      !N34_OWN_BEARER.test(path) &&
      !(N34_SNIPPET.test(path) && N34_PLACEHOLDER.test(line));
    const spelled = N34_PORT_TARGETS.test(path) ? line.replace(N34_PORT_TARGET_NAMES, '') : line;
    const named = sandbox ? N34_READS.test(line) : N34_FILES.test(spelled);
    const banned = port && N34_PORT_BANS.test(line);
    if (!header && !named && !banned && !N34_COMMANDS.test(line)) return [];
    return [
      {
        rule: 'N34',
        path: `${path}:${i + 1}`,
        message: 'an agent CLI owns its credentials; name no credential file or command of it',
      },
    ];
  });
}

const N35_RUST = /^apps\/kira-space-gpui\/crates\/kira-svc-(?:githost|changerequests)\/src\//;
const N35_SETUP = /\/kira-svc-githost\/src\/azure\/setup\.rs$/;
const N35_ANY =
  /auth token|--show-token|get-access-token|\bGH_TOKEN\b|\bGITHUB_TOKEN\b|\bGH_ENTERPRISE_TOKEN\b|\bAZURE_DEVOPS_EXT_PAT\b|\bAuthorization\b|hosts\.yml|\.config\/gh\b|\.azure\/|\bazureProfile\b|\breqwest\b|\bhyper\b/;

export function hostCredentialHits(path: string, source: string): Hit[] {
  if (!N35_RUST.test(path) || N35_SETUP.test(path)) return [];
  return source.split('\n').flatMap((line, i) =>
    /^\s*\/\//.test(line) || !N35_ANY.test(line)
      ? []
      : [
          {
            rule: 'N35',
            path: `${path}:${i + 1}`,
            message: 'gh and az own their credentials: run the CLI and read its output',
          },
        ],
  );
}

export function underTestHits(path: string, source: string): Hit[] {
  const rust = N26_RUST.test(path) && !N26_HOOK_OWNERS.test(path);
  if (!rust && !N26_SPEC.test(path)) return [];
  const re = rust ? N26_UNDER_TEST : N26_DRIVER;
  const hits: Hit[] = [];
  source.split('\n').forEach((line, i) => {
    if (/^\s*(?:\/\/|\/\*|\*\s)/.test(line) || !re.test(line)) return;
    hits.push({
      rule: 'N26',
      path: `${path}:${i + 1}`,
      message: rust
        ? 'app code asks whether a test drives it; only the hook module and test hosts may'
        : 'a spec names its driver; put the difference in the driver adapter',
    });
  });
  return hits;
}

/** Per-file entries whose file is gone. */
export function staleAllowHits(tracked: ReadonlySet<string>): Hit[] {
  const lists = [['N23', 'N23_RUST_PENDING', N23_RUST_PENDING]] as const;
  return lists.flatMap(([rule, name, entries]) =>
    entries
      .filter((p) => !tracked.has(p))
      .map((path) => ({ rule, path, message: `file is gone; remove its ${name} entry` })),
  );
}

function historyHits(): Hit[] {
  const listed = Bun.spawnSync(['git', 'ls-files', '-z'], { cwd: REPO_ROOT, maxBuffer: 1 << 28 });
  const hits: Hit[] = [];
  const tracked = new TextDecoder().decode(listed.stdout).split('\0').filter(Boolean);
  hits.push(...staleAllowHits(new Set(tracked)));
  for (const path of tracked) {
    if (!N21_EXT.test(path) || N21_SKIP.some((r) => r.test(path))) continue;
    const file = join(REPO_ROOT, path);
    if (!existsSync(file)) continue;
    const source = readFileSync(file, 'utf8');
    if (/Code generated|DO NOT EDIT|automatically generated/.test(source.split('\n', 5).join('\n')))
      continue;
    hits.push(...historyCommentHits(path, source));
    if (!path.endsWith('.sql')) hits.push(...brokenCommentHits(path, source));
    hits.push(...pendingWideCommentHits(path, source));
    hits.push(...modelLiteralHits(path, source));
    hits.push(...agentBlockHits(path, source));
    hits.push(...ownerSettingHits(path, source));
    hits.push(...underTestHits(path, source));
    hits.push(...rustFileAccessHits(path, source));
    hits.push(...dockerCredentialHits(path, source));
    hits.push(...agentCredentialHits(path, source));
    hits.push(...hostCredentialHits(path, source));
    hits.push(...clockReadHits(path, source));
  }
  return hits;
}

function collectHits(): Hit[] {
  const hits: Hit[] = [];
  const dirs = new Set<string>();
  const allPaths: string[] = [];
  for (const root of SOURCE_ROOTS) {
    for (const path of walk(root)) {
      if (!/\.(?:vue|ts)$/.test(path)) continue;
      allPaths.push(path);
      hits.push(...fileHits(path, dirs));
    }
  }
  for (const d of dirs) hits.push(JSON.parse(d) as Hit);
  hits.push(
    ...stateAndMenuNameHits(allPaths.filter((p) => STATE_ROOTS.some((r) => p.startsWith(`${r}/`)))),
  );
  hits.push(...specHits());
  hits.push(...rawSqlFileHits());
  hits.push(...selectionHits());
  hits.push(...styleHits());
  hits.push(...historyHits());
  hits.push(...shortcutHits());
  for (const { path, literal } of EVENT_FILES) {
    hits.push(...eventHits(path, readFileSync(join(REPO_ROOT, path), 'utf8'), literal));
  }
  hits.push(
    ...codeParityHits(
      readFileSync(join(REPO_ROOT, GO_CODES_PATH), 'utf8'),
      readFileSync(join(REPO_ROOT, TS_CODES_PATH), 'utf8'),
    ),
  );
  hits.push(
    ...idRegistryHits(
      readFileSync(join(REPO_ROOT, GO_IDS_PATH), 'utf8'),
      readFileSync(join(REPO_ROOT, TS_IDS_PATH), 'utf8'),
      readFileSync(join(REPO_ROOT, RS_IDS_PATH), 'utf8'),
    ),
  );
  hits.push(...catalogHits());
  hits.push(...workflowHits());
  const listed = Bun.spawnSync(['git', 'ls-files', '-z', '--', '*.png', '*.webp'], {
    cwd: REPO_ROOT,
  });
  hits.push(...imageHits(new TextDecoder().decode(listed.stdout).split('\0').filter(Boolean)));
  for (const { dir, baseline, strictFrom } of MIGRATION_SETS) {
    const files = new Map<string, string>();
    for (const name of readdirSync(join(REPO_ROOT, dir)).filter((n) => n.endsWith('.sql'))) {
      files.set(name, readFileSync(join(REPO_ROOT, dir, name), 'utf8'));
    }
    hits.push(...migrationHits(dir, baseline, files, strictFrom));
  }
  return hits;
}

// N29: message catalog of the GPUI app.
const N29_OWNER = /^apps\/kira-space-gpui\/crates\/kira-messages\//;
const N29_NAMES = /kira_(?:i18n|messages)\b/;
const N29_HAND_MADE = /\bMessage::new\s*\(/;

/** UI text is a generated catalog constant; a hand-made `Message` skips the missing-key error. */
export function messageHits(path: string, source: string): Hit[] {
  if (!N26_RUST.test(path) || N29_OWNER.test(path) || !N29_NAMES.test(source)) return [];
  const hits: Hit[] = [];
  source.split('\n').forEach((line, i) => {
    if (/^\s*(?:\/\/|\/\*|\*\s)/.test(line) || !N29_HAND_MADE.test(line)) return;
    hits.push({
      rule: 'N29',
      path: `${path}:${i + 1}`,
      message: 'a message is a constant of the generated catalog, never built by hand',
    });
  });
  return hits;
}

function catalogHits(): Hit[] {
  const listed = Bun.spawnSync(['git', 'ls-files', '-z', '--', 'apps/kira-space-gpui/*.rs'], {
    cwd: REPO_ROOT,
  });
  const hits: Hit[] = [];
  for (const path of new TextDecoder().decode(listed.stdout).split('\0').filter(Boolean)) {
    const file = join(REPO_ROOT, path);
    if (existsSync(file)) hits.push(...messageHits(path, readFileSync(file, 'utf8')));
  }
  return hits;
}

// N30: wall time and zone come from the app's clock.
const N30_RUST =
  /^apps\/kira-space-gpui\/crates\/(?!kira-backend\/|kira-testhost\/)[^/]+\/src\/.+\.rs$/;
const N30_OWNER = /^apps\/kira-space-gpui\/crates\/kira-(?:base|core|service)\/src\/clock\.rs$/;
const N30_READ = /\b(?:SystemTime|Instant|Timestamp|Zoned)::now\b|\bTimeZone::system\b/;

export function clockReadHits(path: string, source: string): Hit[] {
  if (!N30_RUST.test(path) || N30_OWNER.test(path)) return [];
  const hits: Hit[] = [];
  source.split('\n').forEach((line, i) => {
    if (/^\s*(?:\/\/|\/\*|\*\s)/.test(line) || !N30_READ.test(line)) return;
    hits.push({
      rule: 'N30',
      path: `${path}:${i + 1}`,
      message: 'reads the system time or zone; use Clock::now, Clock::zone or the executor clock',
    });
  });
  return hits;
}

// N31: the Rust action compiles against `node_modules`, which the setup action installs.
interface WorkflowStep {
  uses?: string;
  with?: { bun?: unknown };
}

export function rustSetupHits(path: string, source: string): Hit[] {
  const workflow = Bun.YAML.parse(source) as {
    jobs?: Record<string, { steps?: WorkflowStep[] }>;
  };
  const hits: Hit[] = [];
  for (const [job, { steps = [] }] of Object.entries(workflow.jobs ?? {})) {
    let installed = false;
    for (const step of steps) {
      if (step.uses === './.github/actions/setup' && String(step.with?.bun) !== 'false') {
        installed = true;
      } else if (step.uses === './.github/actions/rust' && !installed) {
        hits.push({
          rule: 'N31',
          path,
          message: `job \`${job}\`: run ./.github/actions/setup (bun on) before ./.github/actions/rust`,
        });
      }
    }
  }
  return hits;
}

function workflowHits(): Hit[] {
  const listed = Bun.spawnSync(
    ['git', 'ls-files', '-z', '--', '.github/workflows/*.yml', '.github/workflows/*.yaml'],
    { cwd: REPO_ROOT },
  );
  const paths = new TextDecoder().decode(listed.stdout).split('\0').filter(Boolean);
  return paths.flatMap((path) => {
    const file = join(REPO_ROOT, path);
    return existsSync(file) ? rustSetupHits(path, readFileSync(file, 'utf8')) : [];
  });
}

function specGuardHits(): Hit[] {
  const hit = (path: string, message: string): Hit => ({ rule: 'N28', path, message });
  return specNeutralViolations().map((v) => hit(v.path, v.message));
}

function main(): number {
  const hits = [...collectHits(), ...specGuardHits()];
  for (const h of hits) console.error(`check-conventions: ${h.path}: ${h.rule} ${h.message}`);
  if (hits.length > 0) {
    console.error(
      `check-conventions: ${hits.length} hit(s); see git show bd0c224688d9:docs/v2.2/plans/P266-consistency-audit.md section 2.10 and P267-ui-leftovers.md section 3`,
    );
    return 1;
  }
  console.log('check-conventions: every convention holds.');
  return 0;
}

if (import.meta.main) process.exit(main());
