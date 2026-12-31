/** File classification: every tracked file gets exactly one class and rule. */
export type FileClass = 'prod' | 'test' | 'generated' | 'docs' | 'binary' | 'data' | 'other';
export type FileRule = 'X1' | 'X2' | 'X3' | 'X4' | 'X5' | 'test' | 'prod';

const GENERATED_SEGMENTS = new Set(['generated', 'bindings', 'wire', 'gitwire']);
const BINARY_EXT = /\.(?:png|webp|jpe?g|ico|icns|svg|bin|sb|woff2?|golden)$/i;
const DATA_EXT =
  /\.(?:jsonl?|jsonc|tsv|txt|csv|xml|plist|mmd|sum|lock|sha256|pub|gitkeep|keep|webmanifest)$/i;
const SOURCE_EXT =
  /\.(?:go|ts|mts|mjs|js|vue|rs|sql|sh|lua|ya?ml|astro|css|html|proto|fbs|toml|mod)$/i;
const CONFIG_JSON =
  /(?:^|\/)(?:package\.json|tsconfig[^/]*\.json|components\.json)$|^(?:biome|knip)\.json$|^\.jscpd\.json$|^\.mcp\.json$/;
const TEST_FILE = /(?:_test\.go|\.spec\.ts|\.test\.ts|\.shot\.ts)$/;
const TEST_SEGMENTS = new Set([
  'tests',
  'test',
  'testdata',
  'testing',
  '__tests__',
  'fixtures',
  'testutil',
]);
const TEST_PREFIXES = [
  'internal/flowtest/',
  'apps/kira-space/internal/flowharness/',
  'apps/kira-space/internal/ipcfixture/',
  'apps/kira-space/internal/flows/',
  'apps/kira-space/internal/testseam/',
  'packages/db-fixtures/',
];
const GENERATED_HEADER = /Code generated .* DO NOT EDIT/;

export interface Verdict {
  class: FileClass;
  rule: FileRule;
}

/**
 * First match wins. `head` is the file's first lines (null skips the header test), `generated` is
 * the CodeGraph generated-file set.
 */
export function classify(
  path: string,
  head: readonly string[] | null,
  generated: ReadonlySet<string>,
): Verdict {
  const segments = path.split('/');
  const dirs = segments.slice(0, -1);
  if (
    path.startsWith('docs/') ||
    /\.mdx?$/i.test(path) ||
    path === 'LICENSE' ||
    path === 'NOTICES.md'
  ) {
    return { class: 'docs', rule: 'X1' };
  }
  if (
    dirs.some((d) => GENERATED_SEGMENTS.has(d)) ||
    path === 'packages/shared/protocol/wire.ts' ||
    path.endsWith('.pb.go') ||
    generated.has(path) ||
    (head?.slice(0, 5).some((l) => GENERATED_HEADER.test(l)) ?? false)
  ) {
    return { class: 'generated', rule: 'X2' };
  }
  if (BINARY_EXT.test(path)) return { class: 'binary', rule: 'X3' };
  const inTestdata = dirs.includes('testdata');
  if (DATA_EXT.test(path) && !CONFIG_JSON.test(path)) return { class: 'data', rule: 'X4' };
  if (inTestdata && !SOURCE_EXT.test(path)) return { class: 'data', rule: 'X4' };
  if (
    TEST_FILE.test(path) ||
    dirs.some((d) => TEST_SEGMENTS.has(d)) ||
    TEST_PREFIXES.some((p) => path.startsWith(p))
  ) {
    return { class: 'test', rule: 'test' };
  }
  const shellHook = path.startsWith('.githooks/') && !/\.[^/]+$/.test(path);
  if (SOURCE_EXT.test(path) || CONFIG_JSON.test(path) || shellHook) {
    return { class: 'prod', rule: 'prod' };
  }
  return { class: 'other', rule: 'X5' };
}
