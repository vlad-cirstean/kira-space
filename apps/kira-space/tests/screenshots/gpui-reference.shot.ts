import { execFileSync } from 'node:child_process';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { CAPTURE_LAUNCH } from '@workbench/testing/screenshots/capture';
import { webLocator } from '@workbench/testing/ui/webOnly';
import { defaultSettings } from '../../frontend/src/state/settingsDomain';
import { expect, studioTest as test } from '../ui/fixtures';
import { connectAndExpand } from '../ui/studio/support/connect';
import { typeInto } from '../ui/studio/support/editor';
import { gridCell, gridCellSelector } from '../ui/studio/support/grid';
import { bigRowsFixture } from '../ui/studio/support/postgresFixture';
import { CONTROL, PORT, SPIKE_GRID_PATH } from '../ui/studio/support/spikeGrid';
import { findRow, openRowMenu } from '../ui/studio/support/tree';
import { IPC } from '../ui/support/ipcChannels';

// Reference captures of the web grid and console for the GPUI app (`apps/kira-space-gpui`): same
// data, size and scale, plus measured boxes, fonts and colours. Imports nothing from that
// workspace. Run:
// `bunx playwright test --config=apps/kira-space/playwright.config.ts --project=screenshots
// gpui-reference`.

const ROOT = resolve(__dirname, '../../../..');
const OUT = join(ROOT, 'apps/kira-space-gpui/shots/compare');
const GRID_TESTDATA = join(ROOT, 'apps/kira-space-gpui/examples/grid/testdata');
const CONSOLE_SQL = join(ROOT, 'apps/kira-space-gpui/examples/editor/testdata/console.sql');

// `installCaptureFonts` sets the stylesheet font, but the appearance setting writes it inline and
// wins.
const SETTINGS = {
  channel: IPC.settingsGetAll,
  response: {
    ...defaultSettings,
    appearance: {
      ...defaultSettings.appearance,
      fontFamily: "'JetBrains Mono', Menlo, monospace",
    },
  },
};

const COLUMNS = ['id', 'active', 'created_at', 'col1'];
const ROWS = [0, 1, 2];

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}
interface TextMetric {
  text: string;
  rect: Box;
  fontSize: number;
  fontFamily: string;
  color: string;
}
interface NodeMetric {
  id: string;
  rect: Box;
  background: string;
  texts: TextMetric[];
}

interface Target {
  id: string;
  selector: string;
}

function gridTargets(extra: Target[] = []): Target[] {
  const targets: Target[] = [];
  for (const column of COLUMNS) {
    targets.push({
      id: `grid-header:${column}`,
      selector: `[data-testid="grid-header-cell"][data-column="${column}"]`,
    });
    for (const row of ROWS) {
      targets.push({ id: `grid-cell:${row}:${column}`, selector: gridCellSelector(row, column) });
    }
  }
  for (const row of ROWS) {
    targets.push({
      id: `grid-gutter:${row}`,
      selector: `[data-testid="data-grid"] .slick-row[data-row="${row}"] [data-testid="grid-gutter-cell"]`,
    });
  }
  return [...targets, ...extra];
}

/** Box, background and text nodes (rect, font, colour) of each target, relative to `region`. */
async function measure(page: Page, region: Locator, targets: Target[]): Promise<NodeMetric[]> {
  const origin = await region.evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { x: r.x, y: r.y };
  });
  return page.evaluate(
    ({ targets: list, origin: o }) => {
      const box = (r: DOMRect) => ({
        x: +(r.x - o.x).toFixed(2),
        y: +(r.y - o.y).toFixed(2),
        w: +r.width.toFixed(2),
        h: +r.height.toFixed(2),
      });
      const out: NodeMetric[] = [];
      for (const t of list) {
        const el = document.querySelector(t.selector);
        if (!el) continue;
        const texts: TextMetric[] = [];
        const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
        for (let n = walker.nextNode(); n; n = walker.nextNode()) {
          const text = (n.textContent ?? '').trim();
          if (!text) continue;
          const range = document.createRange();
          range.selectNodeContents(n);
          const style = getComputedStyle(n.parentElement as Element);
          texts.push({
            text,
            rect: box(range.getBoundingClientRect()),
            fontSize: parseFloat(style.fontSize),
            fontFamily: style.fontFamily,
            color: style.color,
          });
        }
        out.push({
          id: t.id,
          rect: box(el.getBoundingClientRect()),
          background: getComputedStyle(el).backgroundColor,
          texts,
        });
      }
      return out;
    },
    { targets, origin },
  ) as Promise<NodeMetric[]>;
}

async function regionSize(locator: Locator): Promise<{ w: number; h: number }> {
  return locator.evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { w: r.width, h: r.height };
  });
}

async function shot(locator: Locator, name: string): Promise<void> {
  await locator.screenshot({
    path: join(OUT, `web-${name}.png`),
    scale: 'device',
    animations: 'disabled',
  });
}

async function exportPage(
  file: string,
  page: { columns: unknown[]; rows: unknown[][] },
): Promise<void> {
  const path = join(GRID_TESTDATA, file);
  await writeFile(path, `${JSON.stringify({ columns: page.columns, rows: page.rows })}\n`);
  // The repo's formatter check covers JSON, so the data is committed the way biome prints it.
  execFileSync(join(ROOT, 'node_modules/.bin/biome'), ['format', '--write', path], {
    stdio: 'ignore',
  });
}

function servedPage(response: unknown): { columns: unknown[]; rows: unknown[][] } {
  return (response as { page: { columns: unknown[]; rows: unknown[][] } }).page;
}

test('gpui reference grid', async ({ relaunch }) => {
  await mkdir(OUT, { recursive: true });
  await mkdir(GRID_TESTDATA, { recursive: true });
  await exportPage('spike-grid.json', servedPage(PORT[0]?.response));
  await exportPage(
    'big-rows.json',
    servedPage(bigRowsFixture('conn-gpui-reference').port[0]?.response),
  );

  const { window: page } = await relaunch({
    ...CAPTURE_LAUNCH,
    control: [...CONTROL, SETTINGS],
    stream: PORT,
  });
  // The first page is 100 rows: the page-size click `connectAndOpenSpikeGrid` does is skipped.
  await connectAndExpand(page, 'Slick Spike DB');
  await (await findRow(page, SPIKE_GRID_PATH)).dblclick();
  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  await expect(gridCell(page, 0, 'id')).toBeVisible();
  await expect(gridCell(page, 0, 'col1')).toBeVisible();
  await settle(page);

  const metrics: Record<string, unknown> = {};
  metrics.grid = {
    region: await regionSize(grid),
    nodes: await measure(page, grid, gridTargets()),
  };
  await shot(grid, 'grid');

  await gridCell(page, 0, 'id').click();
  await gridCell(page, 2, 'active').click({ modifiers: ['Shift'] });
  await settle(page);
  metrics.gridSelection = {
    region: await regionSize(grid),
    nodes: await measure(page, grid, gridTargets()),
  };
  await shot(grid, 'grid-selection');

  await gridCell(page, 0, 'col1').dblclick();
  const editor = webLocator(gridCell(page, 0, 'col1'))
    .locator('input, textarea')
    .first();
  await expect(editor).toBeVisible();
  await settle(page);
  // The value panel opens under the grid and shortens it.
  metrics.gridEditor = {
    region: await regionSize(grid),
    nodes: await measure(page, grid, [
      ...gridTargets(),
      {
        id: 'cell-editor',
        selector: `${gridCellSelector(0, 'col1')} input, ${gridCellSelector(0, 'col1')} textarea`,
      },
    ]),
    editorValue: await editor.inputValue(),
    editorStyle: await editor.evaluate((el) => {
      const s = getComputedStyle(el);
      return {
        fontSize: s.fontSize,
        color: s.color,
        outline: s.outline,
        paddingLeft: s.paddingLeft,
        height: s.height,
        background: s.backgroundColor,
      };
    }),
  };
  await shot(grid, 'grid-editor');
  await page.keyboard.press('Escape');

  await writeFile(join(OUT, 'web-metrics-grid.json'), `${JSON.stringify(metrics, null, 2)}\n`);
});

test('gpui reference console', async ({ relaunch }) => {
  await mkdir(OUT, { recursive: true });
  const sql = await readFile(CONSOLE_SQL, 'utf8');
  const { window: page } = await relaunch({
    ...CAPTURE_LAUNCH,
    control: [...CONTROL, SETTINGS],
    stream: PORT,
  });
  await connectAndExpand(page, 'Slick Spike DB');
  await openRowMenu(page, SPIKE_GRID_PATH);
  await page.click('[data-testid="menu-item-open-console"]');
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();
  // Text without indented lines: pasted indentation is indented again by Monaco's auto indent.
  await typeInto(view, page, sql, { paste: true });
  await expect(view.locator('.view-lines')).toContainText('where id = 4217');
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await expect(view.locator('.monaco-editor.focused')).toHaveCount(0);
  await expect
    .poll(() =>
      view
        .locator('.view-line span[class^="mtk"]')
        .evaluateAll((els) => new Set(els.map((el) => el.className)).size),
    )
    .toBeGreaterThan(3);
  await settle(page);

  const editor = view.locator('.monaco-editor').first();
  const info = await editor.evaluate((root) => {
    const base = root.getBoundingClientRect();
    const box = (r: DOMRect) => ({
      x: +(r.x - base.x).toFixed(2),
      y: +(r.y - base.y).toFixed(2),
      w: +r.width.toFixed(2),
      h: +r.height.toFixed(2),
    });
    const lines = [...root.querySelectorAll('.view-lines .view-line')]
      .map((line) => {
        const el = line as HTMLElement;
        const tokens: { text: string; rect: ReturnType<typeof box>; color: string }[] = [];
        for (const span of el.querySelectorAll('span > span')) {
          if (!span.textContent) continue;
          tokens.push({
            text: span.textContent,
            rect: box(span.getBoundingClientRect()),
            color: getComputedStyle(span).color,
          });
        }
        return { top: el.getBoundingClientRect().y - base.y, text: el.textContent ?? '', tokens };
      })
      .sort((a, b) => a.top - b.top);
    const numbers = [...root.querySelectorAll('.margin-view-overlays .line-numbers')].map((el) => ({
      text: el.textContent ?? '',
      rect: box(el.getBoundingClientRect()),
      color: getComputedStyle(el).color,
      fontSize: getComputedStyle(el).fontSize,
    }));
    const first = root.querySelector('.view-line') as HTMLElement;
    const style = getComputedStyle(first);
    return {
      region: box(base),
      fontSize: style.fontSize,
      fontFamily: style.fontFamily,
      lineHeight: style.lineHeight,
      background: getComputedStyle(root.querySelector('.monaco-editor-background') as Element)
        .backgroundColor,
      numbers,
      lines,
    };
  });
  await writeFile(join(OUT, 'web-metrics-console.json'), `${JSON.stringify(info, null, 2)}\n`);
  await shot(editor, 'console');
});

/** Moves the mouse off the grid (hover paints a row) and lets layout and fonts settle. */
async function settle(page: Page): Promise<void> {
  await page.mouse.move(1, 1);
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
  await page.evaluate(
    () =>
      new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))),
  );
}
