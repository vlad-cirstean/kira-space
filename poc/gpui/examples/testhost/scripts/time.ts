// Time per test on a host, over N runs of the two grid-copy tests, with process start counted and
// not. `bun time.ts [runs]`; `KIRA_POC_HOST` picks the host. Binaries must be built already: a
// no-op `cargo` shadows the driver's build step so that it is not timed.

import { chmodSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { type App, launch } from '../../../specs/driver';

const RUNS = Number(process.argv[2] ?? 50);
const BIG_ROWS = `${import.meta.dir}/../../grid/testdata/big-rows.json`;

const shim = mkdtempSync(`${tmpdir()}/no-cargo-`);
writeFileSync(`${shim}/cargo`, '#!/bin/sh\n');
chmodSync(`${shim}/cargo`, 0o755);

const copy = async (app: App) => {
  await app.setClipboard('');
  await app.press('ctrl-c');
  return (await app.clipboard()) ?? '';
};
const check = (got: string | number, want: string | number) => {
  if (got !== want) throw new Error(`got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
};

const tests: [string, (app: App) => Promise<void>][] = [
  [
    'keyboard copy per selection kind',
    async (app) => {
      const cell = (row: number) => app.node(`grid-cell:${row}:id`);
      await app.node('grid-gutter:0').click();
      await app.node('grid-gutter:1').click({ modifiers: ['shift'] });
      check((await copy(app)).split('\n').length, 2);
      await cell(0).click();
      await cell(2).click({ modifiers: ['shift'] });
      check(await copy(app), '1\n2\n3');
      await cell(1).click();
      check(await copy(app), '2');
    },
  ],
  [
    'typed input edits a cell and copies back',
    async (app) => {
      await app.node('grid-cell:0:hash').click({ clicks: 2 });
      await app.node('cell-editor').waitVisible();
      await app.type('abc');
      await app.press('enter');
      check(await app.node('grid-cell:0:hash').text(), 'abc');
      await app.node('grid-cell:0:hash').click();
      check(await copy(app), 'abc');
    },
  ],
];

const median = (list: number[]) => [...list].sort((a, b) => a - b)[Math.floor(list.length / 2)];
const p95 = (list: number[]) => [...list].sort((a, b) => a - b)[Math.ceil(list.length * 0.95) - 1];

try {
  for (const [name, body] of tests) {
    const excluded: number[] = [];
    const included: number[] = [];
    for (let run = 0; run < RUNS; run++) {
      const started = performance.now();
      const app = await launch('grid', ['--fixture', BIG_ROWS, '--no-status'], {
        KIRA_POC_WINDOW: '746x440',
        PATH: `${shim}:${process.env.PATH}`,
      });
      await app.node('grid-cell:0:id').waitVisible();
      const ready = performance.now();
      await body(app);
      excluded.push(performance.now() - ready);
      await app.close();
      included.push(performance.now() - started);
    }
    process.stdout.write(
      `${name} (${RUNS} runs): start excluded median ${median(excluded)?.toFixed(0)} ms, ` +
        `p95 ${p95(excluded)?.toFixed(0)} ms; start included median ` +
        `${median(included)?.toFixed(0)} ms, p95 ${p95(included)?.toFixed(0)} ms\n`,
    );
  }
} finally {
  rmSync(shim, { recursive: true });
}
