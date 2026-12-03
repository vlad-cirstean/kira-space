import { describe, expect, test } from 'bun:test';
import { setiIconFor } from './setiFileIcon.ts';

// `seti-icons`' bundled data has no `files`/`extensions`/`partials` entry for `go.mod`/`go.sum`/`go.work` (see setiFileIcon.ts), so they fell through to the default icon. Each now resolves to the same icon and colour as a `.go` file.
describe('setiIconFor — Go tooling filenames route to the .go icon', () => {
  const goIcon = setiIconFor('main.go');

  test('a plain .go file resolves to a real (non-default) icon', () => {
    // The default/unknown icon's own colour is `var(--kira-fg-muted)` (setiFileIcon.ts's own
    // module doc comment) — a real language icon never resolves to that.
    expect(goIcon.color).not.toBe('var(--kira-fg-muted)');
  });

  for (const name of ['go.mod', 'go.sum', 'go.work', 'go.work.sum']) {
    test(`${name} resolves to the same icon as a .go file, not the generic default`, () => {
      const icon = setiIconFor(name);
      expect(icon.maskUrl).toBe(goIcon.maskUrl);
      expect(icon.color).toBe(goIcon.color);
    });
  }

  test('a nested path still resolves go.mod correctly (basename-only matching)', () => {
    const icon = setiIconFor('backend/service/go.mod');
    expect(icon.maskUrl).toBe(goIcon.maskUrl);
    expect(icon.color).toBe(goIcon.color);
  });

  test('an unrelated file ending in "sum" is not swept up by the go.sum override', () => {
    // Guards the exact-basename match in GO_TOOLING_FILENAMES against a too-broad implementation
    // (e.g. a suffix/substring check) that would also catch something like "checksum".
    const icon = setiIconFor('checksum');
    expect(icon.maskUrl).not.toBe(goIcon.maskUrl);
  });
});

// `seti-icons@0.0.4`'s definitions.json is stale for the TypeScript/TSX test-file pair (still yellow); VS Code's vs-seti-icon-theme.json renders every test/spec file orange (#e37933), same glyph as the plain file.
describe('setiIconFor — test/spec files render orange, matching VS Code exactly', () => {
  const ORANGE = '#e37933';

  for (const name of [
    'foo.spec.ts',
    'foo.spec.ts',
    'foo.spec.tsx',
    'foo.spec.tsx',
    'foo.test.cjs',
    'foo.spec.cjs',
    'foo.test.mjs',
    'foo.spec.mjs',
  ]) {
    test(`${name} is orange, not seti-icons' own stale yellow`, () => {
      expect(setiIconFor(name).color).toBe(ORANGE);
    });
  }

  test('a plain .ts file (no test/spec) is unaffected — still blue', () => {
    expect(setiIconFor('foo.ts').color).toBe('#519aba');
  });

  test('.test.js/.spec.js were already correct and stay untouched by the override', () => {
    expect(setiIconFor('foo.test.js').color).toBe(ORANGE);
    expect(setiIconFor('foo.spec.js').color).toBe(ORANGE);
  });

  test('the glyph itself is unchanged by the color override — same icon as the plain file', () => {
    // The whole point of VS Code's own _typescript_1 icon def: identical fontCharacter to
    // _typescript, only fontColor differs. This repo's CSS-mask equivalent is maskUrl.
    expect(setiIconFor('foo.spec.ts').maskUrl).toBe(setiIconFor('foo.ts').maskUrl);
  });

  test('a nested path still resolves the override correctly (basename-only matching)', () => {
    expect(setiIconFor('src/components/Widget.spec.tsx').color).toBe(ORANGE);
  });
});

describe('setiIconFor — ignored files use VS Code’s own real ignore colour', () => {
  test('ignore colour is the real VS Code value, not the old guessed grey-light', () => {
    expect(setiIconFor('.gitignore').color).not.toBe('#6d8086');
  });
});
