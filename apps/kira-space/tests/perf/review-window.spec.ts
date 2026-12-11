import { expect, type Page } from '@playwright/test';
import { flick, startFrames, stopFrames } from '@workbench/testing/ui/perfProbe';
import { AGENT_PANEL_ON, reviewTest } from '../ui/fixtures';
import { IPC } from '../ui/support/ipcChannels';
import { GIT, reviewControl, t, target } from '../ui/support/reviewHunkDiff';

// Prints `REVIEWUI` lines; asserts nothing. `bunx playwright test -c
// apps/kira-space/playwright.perf.config.ts --project=perf review-window`.

const N = Number(process.env.KIRA_REVIEW_FILES ?? 3000);
const LINES = Number(process.env.KIRA_REVIEW_LINES ?? 400);
const files = Array.from({ length: N }, (_, i) => ({
  change: {
    kind: 'modified',
    path: `pkg${String(i % 40).padStart(2, '0')}/sub${i % 7}/file${String(i).padStart(4, '0')}.ts`,
    similarity: 0,
  },
  review: { kind: i % 2 ? 'full' : 'none', changedSinceReview: i % 10 === 0 },
}));
const TEXT = Array.from({ length: LINES }, (_, i) => `export const v${i} = ${i};\n`).join('');

const settle = (page: Page) =>
  page.evaluate(
    () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))),
  );

async function timed(page: Page, label: string, act: () => Promise<void>): Promise<void> {
  const t0 = Date.now();
  await act();
  await settle(page);
  console.log(`REVIEWUI ${label} ms=${Date.now() - t0}`);
}

/** Git requests so far, by method, with equal-params repeats flagged (`REVIEWCALLS`). */
async function gitCalls(page: Page, label: string, from: number): Promise<number> {
  const { reqs, params } = await page.evaluate(() => {
    const w = window as unknown as { __kiraGitRequests: string[]; __kiraGitParams: unknown[] };
    return { reqs: w.__kiraGitRequests.slice(), params: w.__kiraGitParams.slice() };
  });
  const by = new Map<string, number>();
  const dup = new Map<string, number>();
  reqs.slice(from).forEach((m, i) => {
    by.set(m, (by.get(m) ?? 0) + 1);
    const k = `${m} ${JSON.stringify(params[from + i] ?? null)}`;
    dup.set(k, (dup.get(k) ?? 0) + 1);
  });
  console.log(
    `REVIEWCALLS ${label} total=${reqs.length - from} ${[...by].map(([m, n]) => `${m}=${n}`).join(' ')}`,
  );
  for (const [k, n] of dup)
    if (n > 1) console.log(`REVIEWCALLS ${label} DUP x${n} ${k.slice(0, 160)}`);
  return reqs.length;
}

reviewTest('review window, big PR', async ({ relaunch }) => {
  const start = Date.now();
  const { window: page } = await relaunch({
    storage: AGENT_PANEL_ON,
    control: reviewControl([
      { channel: IPC.windowsEnsure, response: { mode: 'git' } },
      {
        channel: IPC.codeWorkspaceListRepos,
        response: [
          {
            id: target.codeRepoId,
            name: 'web-app',
            root: '/tmp/web-app',
            repoId: target.gitRepoId,
            sortOrder: 1,
            color: 'none',
            createdAt: '2026-01-01T00:00:00.000Z',
          },
        ],
      },
    ]),
    gitStream: {
      ...GIT,
      extraResults: {
        ...GIT.extraResults,
        'review.files': { ...GIT.extraResults['review.files'], files },
        'file.read': { kind: 'found', content: TEXT },
        'review.snapshot': { kind: 'none', text: null, reviewedAtSha: null },
        'review.fileDiff': {
          path: 'x',
          deltaSource: 'noSnapshot',
          body: { kind: 'text', hunks: [] },
          reviewedRanges: [],
          lineCount: LINES,
          reviewedAtSha: null,
        },
        'review.mark': { review: { kind: 'full', changedSinceReview: false } },
        'review.markMany': { results: [] },
      },
    },
  });
  const rows = page.locator(`${t('review-files-tree')} ${t('file-tree-row')}`);
  await rows.first().waitFor();
  await settle(page);
  const dom = await page.evaluate(() => document.getElementsByTagName('*').length);
  console.log(
    `REVIEWUI files=${N} boot ms=${Date.now() - start} rows=${await rows.count()} dom=${dom}`,
  );

  let seen = await gitCalls(page, 'windowOpen', 0);
  const fileRows = rows.filter({ hasText: '.ts' });
  for (let k = 1; k <= 5; k++) {
    if (k === 2) seen = await gitCalls(page, 'firstFileOpen', seen);
    await timed(page, 'open', async () => {
      await fileRows.nth(k).click();
      await page
        .locator(`${t('repo-diff-editor')} .monaco-diff-editor .editor.modified .view-line`)
        .first()
        .waitFor();
    });
  }
  seen = await gitCalls(page, 'fileSwitch x4', seen);
  for (let k = 0; k < 3; k++) {
    await timed(page, 'mark', () =>
      rows
        .nth(10 + k * 3)
        .getByRole('checkbox')
        .click(),
    );
  }
  await timed(page, 'folderMark', () => page.locator(t('review-folder-check')).nth(1).click());
  await page.locator(t('review-pane-files')).click();
  const filterStart = Date.now();
  await timed(page, 'filter', () => page.keyboard.type('file12'));
  // The list may fold after the input settles; wait for the filtered rows.
  await expect.poll(() => fileRows.first().innerText()).toContain('file12');
  console.log(`REVIEWUI filterShown ms=${Date.now() - filterStart}`);
  if (process.env.KIRA_REVIEW_FLICK) {
    await page.locator(t('review-files-tree')).hover();
    for (const [label, opts] of [
      ['down', { startDelta: 120 }],
      ['up', { startDelta: 120, direction: -1 as const }],
    ] as const) {
      await page.waitForTimeout(1000);
      await startFrames(page);
      const { distancePx } = await flick(page, opts);
      const f = await stopFrames(page);
      console.log(
        `REVIEWFLICK files=${N} ${label} ${Math.round(distancePx)}px p50=${f.p50Ms.toFixed(0)} p95=${f.p95Ms.toFixed(0)} max=${f.maxMs.toFixed(0)} over50=${f.over50Ms} over100=${f.over100Ms}`,
      );
    }
  }
});
