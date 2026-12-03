/** `seti-icons` is the only surveyed option with icon bodies and filename mapping. `white`
 * resolves to muted foreground; `#d4d7d6` is invisible on light themes. */
import { themeIcons } from 'seti-icons';

const themed = themeIcons({
  blue: '#519aba',
  green: '#8dc149',
  orange: '#e37933',
  pink: '#f55385',
  purple: '#a074c4',
  red: '#cc3e44',
  yellow: '#cbcb41',
  grey: '#4d5a5e',
  'grey-light': '#6d8086',
  ignore: '#41535b',
  white: 'var(--kira-fg-muted)',
});

export interface SetiFileIcon {
  /** A CSS mask keeps `FileTree.vue`'s `background-color` theming working; an `<img>`/inline SVG
   * would bake `color` in. */
  readonly maskUrl: string;
  readonly color: string;
}

/** Built once per session, keyed by SVG body (several filenames share an icon); the package
 * README warns against inlining 100K of SVG strings. */
const maskUrlCache = new Map<string, string>();

function maskUrlFor(svg: string): string {
  const cached = maskUrlCache.get(svg);
  if (cached !== undefined) return cached;
  // `seti-icons` SVG has no `xmlns`; a CSS `mask-image` data URL without it renders fully
  // transparent in Chromium, silently.
  const namespaced = svg.includes('xmlns=')
    ? svg
    : svg.replace('<svg ', '<svg xmlns="http://www.w3.org/2000/svg" ');
  const url = `url("data:image/svg+xml,${encodeURIComponent(namespaced)}")`;
  maskUrlCache.set(svg, url);
  return url;
}

/** `getDetails` tries `.mod` for `go.mod`, never `.go`, so Go tooling files fall to the default
 * icon; drop once `seti-icons` covers them. */
const GO_TOOLING_FILENAMES = new Set(['go.mod', 'go.sum', 'go.work', 'go.work.sum']);
/** Resolves to the `.go` icon; drives `GO_TOOLING_FILENAMES`' lookup through `themed()`. */
const GO_EXTENSION_LOOKUP_NAME = 'main.go';

/** As VS Code: `seti-icons@0.0.4` is stale for TS/TSX and has no `.cjs`/`.mjs` test entry.
 * Longest suffix first, so `.spec.ts` beats `.ts`. */
const TEST_FILE_ORANGE = '#e37933';
const TEST_FILE_COLOR_OVERRIDES: readonly string[] = [
  '.test.ts',
  '.spec.ts',
  '.test.tsx',
  '.spec.tsx',
  '.test.cjs',
  '.spec.cjs',
  '.test.mjs',
  '.spec.mjs',
];

function testFileColorOverride(basename: string): string | undefined {
  const lower = basename.toLowerCase();
  return TEST_FILE_COLOR_OVERRIDES.some((suffix) => lower.endsWith(suffix))
    ? TEST_FILE_ORANGE
    : undefined;
}

/** `getDetails` slices from the first `.`, so a dotted directory would poison extension
 * matching; take the basename once here. */
export function setiIconFor(path: string): SetiFileIcon {
  const basename = path.slice(path.lastIndexOf('/') + 1);
  const lookupName = GO_TOOLING_FILENAMES.has(basename) ? GO_EXTENSION_LOOKUP_NAME : basename;
  const { svg, color } = themed(lookupName);
  return { maskUrl: maskUrlFor(svg), color: testFileColorOverride(basename) ?? color };
}
