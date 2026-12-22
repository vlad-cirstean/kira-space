// The keyboard half of apps/kira-space/tests/ui/studio/grid-copy-menu.spec.ts, "data grid —
// right-click copy matches the keyboard per selection kind", against the GPUI grid. Same rows
// (the first page of `bigRowsFixture`), same clicks, same clipboard assertions. The `menuCopy`
// lines are not translated: the example has no context menu.

import { afterAll, beforeAll, expect, test } from 'bun:test';
import { type App, launch } from './driver';

const BIG_ROWS = `${import.meta.dir}/../examples/grid/testdata/big-rows.json`;

let app: App;
const cell = (row: number, column: string) => app.node(`grid-cell:${row}:${column}`);
const gutter = (row: number) => app.node(`grid-gutter:${row}`);

// Empties the clipboard first, as the Playwright `keyboardCopy` does.
const keyboardCopy = async (): Promise<string> => {
  await app.setClipboard('');
  await app.press('ctrl-c');
  return (await app.clipboard()) ?? '';
};

beforeAll(async () => {
  app = await launch('grid', ['--fixture', BIG_ROWS, '--no-status'], {
    KIRA_POC_WINDOW: '746x440',
  });
  await cell(0, 'id').waitVisible();
}, 120_000);

afterAll(async () => {
  await app.close();
});

test('keyboard copy per selection kind', async () => {
  await gutter(0).click();
  await gutter(1).click({ modifiers: ['shift'] });
  const kbRows = await keyboardCopy();
  expect(kbRows.split('\n')).toHaveLength(2);

  await cell(0, 'id').click();
  await cell(2, 'id').click({ modifiers: ['shift'] });
  expect(await keyboardCopy()).toBe('1\n2\n3');

  await cell(1, 'id').click();
  expect(await keyboardCopy()).toBe('2');
}, 60_000);

test('typed input edits a cell and copies back', async () => {
  await cell(0, 'hash').click({ clicks: 2 });
  await app.node('cell-editor').waitVisible();
  await app.type('abc');
  await app.press('enter');
  expect(await cell(0, 'hash').text()).toBe('abc');
  await cell(0, 'hash').click();
  expect(await keyboardCopy()).toBe('abc');
}, 60_000);
