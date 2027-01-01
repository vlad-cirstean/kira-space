#!/usr/bin/env bun
/**
 * Whole-program Go dead code. Usage: bun run lint:dead:go [--update]
 * `deadcode -test` per Go module on linux, darwin (purego) and the root's `kiratest` build; a
 * function counts only when dead on every pass, so code of one OS or build is not flagged by
 * another. Key `<file>:<func>`, no line.
 */
import { join } from 'node:path';
import { ROOT } from '../dedup/config';
import { buildHostTool, goModuleDirs, osPasses, run } from './gotool';
import { type Metrics, runRatchet } from './ratchet';

interface Pkg {
  Funcs: { Name: string; Position: { File: string; Line: number } }[];
}

async function measure() {
  const tool = await buildHostTool('golang.org/x/tools/cmd/deadcode');
  try {
    // Sequential: each pass type-checks the whole program, and parallel passes exhaust small CI
    // and sandbox memory.
    const results: { dir: string; label: string; found: Map<string, number> }[] = [];
    for (const dir of goModuleDirs()) {
      // The test backend is compiled only under `kiratest`: what it alone calls is not dead.
      const passes = osPasses(dir);
      if (dir === '.') passes.push({ label: 'kiratest', env: {}, tags: ['kiratest'] });
      for (const p of passes) {
        const tags = p.tags.length ? ['-tags', p.tags.join(',')] : [];
        const out = await run([tool.bin, '-test', '-json', ...tags, './...'], {
          cwd: join(ROOT, dir),
          env: p.env,
        });
        const pkgs = JSON.parse(out || '[]') as Pkg[] | null;
        const found = new Map<string, number>();
        for (const pkg of pkgs ?? [])
          for (const f of pkg.Funcs) {
            found.set(
              `${dir === '.' ? '' : `${dir}/`}${f.Position.File}:${f.Name}`,
              f.Position.Line,
            );
          }
        results.push({ dir, label: p.label, found });
      }
    }
    const dead = new Map<string, number>();
    const byDir = Map.groupBy(results, (r) => r.dir);
    for (const rs of byDir.values()) {
      for (const [k, line] of rs[0].found) {
        if (rs.every((r) => r.found.has(k))) dead.set(k, line);
      }
    }
    const metrics: Metrics = Object.fromEntries([...dead.keys()].map((k) => [k, 1]));
    const info = results.map((r) => `${r.dir} ${r.label}: ${r.found.size} unreachable`);
    return {
      metrics,
      info,
      detail: (k: string) => [
        `${k.replace(/:[^:]*$/, '')}:${dead.get(k)}: unreachable ${k.split(':').pop()}`,
      ],
    };
  } finally {
    tool.cleanup();
  }
}

if (import.meta.main) {
  process.exit(
    await runRatchet({
      name: 'lint:dead:go',
      baselinePath: join(ROOT, 'scripts', 'checks', 'baselines', 'deadgo.json'),
      measure,
    }),
  );
}
