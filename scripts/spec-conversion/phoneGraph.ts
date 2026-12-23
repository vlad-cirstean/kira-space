/** The source files the phone build bundles. A conversion edit (a new test id, a moved constant)
 * must not land in one.
 *
 *   bun scripts/spec-conversion/phoneGraph.ts              print the graph
 *   bun scripts/spec-conversion/phoneGraph.ts <file>...    fail for a file the phone app bundles
 */
import { relative, resolve } from 'node:path';
import { build } from 'vite';

const root = resolve(import.meta.dir, '../..');

export async function phoneGraph(): Promise<Set<string>> {
  const files = new Set<string>();
  await build({
    configFile: resolve(root, 'apps/kira-space/frontend/vite.mobile.config.ts'),
    logLevel: 'error',
    build: { write: false },
    plugins: [
      {
        name: 'phone-graph',
        moduleParsed(module) {
          const path = relative(root, module.id.split('?')[0] ?? '');
          if (/^(apps|packages)\//.test(path) && !path.includes('node_modules')) files.add(path);
        },
      },
    ],
  });
  return files;
}

if (import.meta.main) {
  const graph = await phoneGraph();
  const asked = process.argv.slice(2).map((file) => relative(root, resolve(file)));
  if (asked.length === 0) console.log([...graph].sort().join('\n'));
  const inside = asked.filter((file) => graph.has(file));
  for (const file of inside) console.error(`${file} is in the phone build`);
  process.exit(inside.length ? 1 : 0);
}
