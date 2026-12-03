/**
 * Per-language file icons for `FileTree.vue` (codicons has one shared glyph for every source language). `seti-icons` (MIT) repackages jesseweed/seti-ui as plain JSON: the only surveyed option with both an icon body table and a filename/extension/partial mapping, no vendored binary or LESS build (`NOTICES.md` credits both).
 * Palette: `seti-ui@1.11.0` `styles/ui-variables.less`, the hexes `vs-seti` uses. `white` is not `#d4d7d6` (invisible on a light theme): it resolves to the host's muted foreground. `ignore` is `#41535b`, VS Code's `vs-seti-icon-theme.json` value.
 */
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
  /** `mask-image`-ready `url("data:image/svg+xml,...")`: a CSS mask keeps `FileTree.vue`'s
   *  `background-color` theming working (an `<img>`/inline SVG would bake `color` into the asset). */
  readonly maskUrl: string;
  readonly color: string;
}

/** One data URL per distinct icon SVG, built once per session (~10-20 icons; the package README
 *  warns against inlining 100K of SVG strings). Keyed by SVG body: several filenames share an icon. */
const maskUrlCache = new Map<string, string>();

function maskUrlFor(svg: string): string {
  const cached = maskUrlCache.get(svg);
  if (cached !== undefined) return cached;
  // `seti-icons` SVG strings have no `xmlns`; a CSS `mask-image` data URL without it renders fully
  // transparent in Chromium with no warning. Inject it on the root `<svg>` tag.
  const namespaced = svg.includes('xmlns=')
    ? svg
    : svg.replace('<svg ', '<svg xmlns="http://www.w3.org/2000/svg" ');
  const url = `url("data:image/svg+xml,${encodeURIComponent(namespaced)}")`;
  maskUrlCache.set(svg, url);
  return url;
}

/** `seti-icons` has no `files` entry for these: `getDetails` checks `files` (exact name), then walks `extensions` from `fileName.indexOf('.')` (`go.mod` tries `.mod`, never `.go`), then `partials`, so `go.mod`/`go.sum`/`go.work`/`go.work.sum` fall to the default icon. Routed through `themed()` like a `.go` file; a future `seti-icons` entry takes over once this override is removed. */
const GO_TOOLING_FILENAMES = new Set(['go.mod', 'go.sum', 'go.work', 'go.work.sum']);
/** Any filename `seti-icons`' own extension-matching would resolve to the `.go` icon — used only
 *  to drive `GO_TOOLING_FILENAMES`' lookup through the real `themed()` call above. */
const GO_EXTENSION_LOOKUP_NAME = 'main.go';

/** A test/spec file keeps its language glyph in orange (`#e37933`), as VS Code's `vs-seti-icon-theme.json` does. `seti-icons@0.0.4` is stale for TS/TSX (still yellow) and has no `.cjs`/`.mjs` test entry; JS is already orange. Matched against the lower-cased basename's suffix, longest first, so `foo.spec.ts` matches `.test.ts` before `.ts`. */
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

/** `path` may be full: `seti-icons`' `getDetails` slices from the first `.`, so a dotted directory would poison extension matching. The basename is taken here, once. */
export function setiIconFor(path: string): SetiFileIcon {
  const basename = path.slice(path.lastIndexOf('/') + 1);
  const lookupName = GO_TOOLING_FILENAMES.has(basename) ? GO_EXTENSION_LOOKUP_NAME : basename;
  const { svg, color } = themed(lookupName);
  return { maskUrl: maskUrlFor(svg), color: testFileColorOverride(basename) ?? color };
}
