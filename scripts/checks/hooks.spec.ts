import { afterAll, describe, expect, test } from 'bun:test';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';

const scripts = join(import.meta.dir, '..');
const repo = join(scripts, '..');
const root = mkdtempSync(join(tmpdir(), 'kira-hooks-'));

afterAll(() => rmSync(root, { recursive: true, force: true }));

const { GIT_DIR: _dir, GIT_INDEX_FILE: _index, GIT_WORK_TREE: _tree, ...env } = process.env;

/** `check-tokens.sh` over a repository that holds `line` in one app crate. */
function refuses(line: string): boolean {
  const dir = mkdtempSync(join(root, 'r-'));
  const put = (path: string, text: string) => {
    mkdirSync(dirname(join(dir, path)), { recursive: true });
    writeFileSync(join(dir, path), text);
  };
  mkdirSync(join(dir, 'scripts'));
  // The script stops before its checks when a scan root is missing.
  for (const root of [
    'apps/kira-space/frontend/src',
    'packages/theme/src',
    'packages/workbench/src',
    'packages/git-ui/src',
    'packages/docker-ui/src',
  ]) {
    mkdirSync(join(dir, root), { recursive: true });
  }
  copyFileSync(join(scripts, 'check-tokens.sh'), join(dir, 'scripts/check-tokens.sh'));
  put('apps/kira-space-gpui/crates/kira-core/src/view.rs', `${line}\n`);
  Bun.spawnSync(['git', 'init', '-q'], { cwd: dir, env });
  Bun.spawnSync(['git', 'add', '-A'], { cwd: dir, env });
  const run = Bun.spawnSync(['sh', 'scripts/check-tokens.sh'], { cwd: dir, env });
  return run.stderr.toString().includes('colour or opacity literal');
}

describe('check-tokens.sh', () => {
  test('refuses a colour made outside kira-ui', () => {
    for (const line of [
      'let a = rgb(0x102030);',
      'let a = gpui::hsla(0., 0., 0., 1.);',
      'let a = theme.rgba(value);',
      'let a = x.hsl(',
    ]) {
      expect(refuses(line), line).toBe(true);
    }
  });

  test('accepts a token read by method', () => {
    expect(refuses('div().bg(colours::BG.hsla()).text_color(colours::FG.rgba())')).toBe(false);
  });
});

describe('rust_targets', () => {
  const targets = (path: string) =>
    Bun.spawnSync(['sh', '-c', '. scripts/hook-scope.sh; rust_targets "$1"', 'sh', path], {
      cwd: repo,
      env,
    })
      .stdout.toString()
      .trim();

  test('a build input outside the crates runs the Rust checks', () => {
    expect(targets('packages/theme/src/tokens.css')).toBe('kira-ui');
    expect(targets('apps/kira-space-gpui/vendor/gpui-component/src/lib.rs')).toBe('all');
    expect(targets('packages/theme/src/base.css')).toBe('');
  });
});
