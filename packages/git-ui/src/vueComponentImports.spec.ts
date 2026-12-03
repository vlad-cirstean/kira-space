/** Fails on a default type-only import of a `.vue` component: `import type` erases the value, Vue
 * renders an unknown element, and typecheck, lint and build miss it (biome's safe fix reintroduces
 * it). */

import { describe, expect, test } from 'bun:test';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

const GIT_UI_SRC = import.meta.dir;

// Matches a default type-only component import, not a named one (legitimate).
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
