/**
 * Guards a defect class: a `.vue` file's default export is a *value* (the component object the
 * template instantiates). `import type` erases it at compile time, so Vue renders the tag as an
 * unknown element, and nothing else in the toolchain catches it: it typechecks, it lints clean
 * (`biome check` classifies `useImportType` as a warning and exits 0), it builds, and `bun run
 * format` actively *reintroduces* it (biome's "safe fix" turns a correct value import back into
 * `import type` when a component is referenced only in a type position, e.g.
 * `ref<InstanceType<typeof X>>`).
 *
 * This walks every `.vue` file under `packages/git-ui/src` and fails on any *default* type-only
 * import from another `.vue` file. Named type imports are legitimate (a named export can be a real
 * type with no runtime value) and are not matched.
 */

import { describe, expect, test } from 'bun:test';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

const GIT_UI_SRC = import.meta.dir;

// Matches `import type X from '…something.vue'` (a *default* type-only import of a component),
// but not `import type { X } from '…something.vue'` (a named type import, which is legitimate).
const BAD_DEFAULT_TYPE_IMPORT = /^import type\s+[A-Za-z_$][\w$]*\s+from\s+['"].*\.vue['"]/m;

function walkVueFiles(dir: string): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      out.push(...walkVueFiles(full));
    } else if (entry.endsWith('.vue')) {
      out.push(full);
    }
  }
  return out;
}

describe('no .vue file is imported as a default `import type` (G14 F1/F3)', () => {
  const files = walkVueFiles(GIT_UI_SRC);

  test('sanity: the walk found .vue files', () => {
    expect(files.length).toBeGreaterThan(0);
  });

  test('no file matches the bad-import pattern', () => {
    const offenders: string[] = [];
    for (const file of files) {
      const text = readFileSync(file, 'utf8');
      const lines = text.split('\n');
      for (let i = 0; i < lines.length; i++) {
        if (BAD_DEFAULT_TYPE_IMPORT.test(lines[i])) {
          offenders.push(`${file}:${i + 1}: ${lines[i].trim()}`);
        }
      }
    }
    if (offenders.length > 0) {
      throw new Error(
        `Found ${offenders.length} default \`import type\` of a .vue component. A .vue file's ` +
          'default export is a value — the component object the template instantiates — and ' +
          '`import type` erases it, so Vue renders the tag as an unknown element instead of the ' +
          'real component (G14 F1/F3). Use a plain import, with a `biome-ignore ' +
          'lint/style/useImportType` comment if the script only references the component in a ' +
          `type position (e.g. \`ref<InstanceType<typeof X>>\`):\n${offenders.join('\n')}`,
      );
    }
  });
});
