import { expect, part, scroll, settle, test, type UiPage, webEval } from './fixtures';
import { freezeClock, runCoalesceWindow } from './support/clock';
import {
  gitStreamDelivered,
  gitStreamEmit,
  gitStreamRelease,
  gitStreamRequests,
  installGitStreamMock,
} from './support/gitStreamMock';
import { BASE_RESULTS, PORT_CONTROL, PORT_REPO, type Relaunch } from './support/gitUiPortFixtures';
import {
  HEAD_NEXT_SHA,
  HISTORY_ROWS,
  historyRows,
  historySha,
  PAGE_SIZE,
  pageChunks,
  refsList,
  rewalkRows,
} from './support/graphBranchHistoryFixture';
import type { GraphStreamChunkFixture } from './support/graphStreamFixture';
import {
  armAfterLayout,
  installLayoutWorkerProbe,
  layoutReplies,
  raceSubject,
} from './support/layoutWorkerProbe';
import { trackErrors } from './support/pageErrors';

// Commits never go blank and the list never collapses to placeholders while the user scrolls,
// clicks or loads more.

const GRID = '[data-testid="commit-grid"]';
const HOST = '[data-testid="grid-host"]';
const VIEWPORT = `${HOST} ${part('grid-viewport-left')}`;
const HISTORY = historyRows(0, HISTORY_ROWS);

const loadButton = (p: UiPage) =>
  p.locator('[data-testid="repo-graph-host"]').getByRole('button', { name: /^Load / });
const refreshButton = (p: UiPage) =>
  p.locator('[data-testid="repo-graph-host"]').getByRole('button', { name: 'Refresh' });
const subjectOf = (p: UiPage, row: number) =>
  p.locator(`${GRID} ${part('grid-row')}[data-row="${row}"] [data-testid="message-subject"]`);

interface OpenOptions {
  readonly opens: readonly (readonly GraphStreamChunkFixture[])[];
  readonly refs?: unknown;
  readonly holdAfter?: number;
  readonly holdOpen?: number;
  /** Browser only: counts layout worker replies. */
  readonly probeLayout?: boolean;
}

async function openGraph(relaunch: Relaunch, options: OpenOptions): Promise<UiPage> {
  const { window: page } = await relaunch({ control: PORT_CONTROL });
  if (options.probeLayout) await installLayoutWorkerProbe(page);
  await installGitStreamMock(
    page,
    PORT_REPO.repoId,
    {
      ...BASE_RESULTS,
      'refs.list': options.refs ?? refsList(historySha(0)),
      'graph.loadMore': { started: true },
    },
    undefined,
    options.opens,
    options.holdAfter,
    options.holdOpen,
  );
  await page.locator(`[data-testid="repo-row"][data-repo-id="${PORT_REPO.id}"]`).click();
  await expect(subjectOf(page, 0)).toHaveText('commit 0');
  await expect(loadButton(page)).toBeVisible();
  return page;
}

const frames = (p: UiPage) => settle(p, 'the grid repaints what the scroll uncovered');

const hostRowCount = async (p: UiPage) => {
  const host = p.locator(HOST);
  return (await host.getAttribute('data-rowcount')) ?? (await host.getAttribute('aria-rowcount'));
};

/** The rows any part of which is inside the viewport, in row order. */
async function visibleRows(p: UiPage) {
  const view = (await p.locator(VIEWPORT).boundingBox())!;
  const found = [];
  for (const row of await p.locator(`${HOST} ${part('grid-row')}`).all()) {
    const box = await row.boundingBox();
    if (!box || box.y + box.height <= view.y + 1 || box.y >= view.y + view.height - 1) continue;
    const subject = row.locator(
      '[data-testid="message-subject"], [data-testid="graph-collapsed-row"]',
    );
    found.push({
      row,
      index: Number(await row.getAttribute('data-row')),
      height: box.height,
      subject: (await subject.count()) > 0 ? ((await subject.first().textContent()) ?? '') : '',
    });
  }
  return found.sort((a, b) => a.index - b.index);
}

async function gridProblems(p: UiPage, rowCount?: number): Promise<string[]> {
  const view = (await p.locator(VIEWPORT).boundingBox())!;
  const host = (await p.locator(HOST).boundingBox())!;
  const total = Number((await hostRowCount(p)) ?? 0);
  const rows = await visibleRows(p);

  const problems: string[] = [];
  for (const { row, index, subject } of rows) {
    if (subject.trim() === '') problems.push(`row ${index}: no text`);
    const drawn = row.locator(
      `[data-testid="graph-svg"] ${part('graph-node')}, [data-testid="graph-svg"] ${part('graph-edge')}`,
    );
    if ((await drawn.count()) === 0) problems.push(`row ${index}: no graph`);
  }
  const rowHeight = Math.min(...rows.map((r) => r.height));
  const wanted = Math.min(total, Math.floor(view.height / rowHeight) - 1);
  if (rows.length < wanted) {
    const { top } = await scroll(p.locator(VIEWPORT)).read();
    problems.push(
      `only ${rows.length} rows visible, wanted ${wanted}; scrollTop ${top}, rowcount ${total}`,
    );
  }
  const gap = host.y + host.height - (view.y + view.height);
  if (Math.abs(gap) > 2) problems.push(`host bottom is ${gap}px below the viewport bottom`);
  if (rowCount !== undefined && total !== rowCount) {
    problems.push(`rowcount ${total}, wanted ${rowCount}`);
  }
  return problems;
}

interface Snapshot {
  readonly rowCount: string | null;
  readonly scrollTop: number;
  readonly subjects: readonly string[];
}

async function snapshot(p: UiPage): Promise<Snapshot> {
  return {
    rowCount: await hostRowCount(p),
    scrollTop: (await scroll(p.locator(VIEWPORT)).read()).top,
    subjects: (await visibleRows(p)).map((r) => r.subject),
  };
}

async function setScrollTop(p: UiPage, top: number | 'end'): Promise<void> {
  const viewport = scroll(p.locator(VIEWPORT));
  await viewport.to({ top: top === 'end' ? (await viewport.read()).height : top });
  await frames(p);
}

async function scrollToCollapsedRow(p: UiPage): Promise<void> {
  const collapsed = p.locator(`${GRID} [data-testid="graph-collapsed-row"]`);
  const step = await scroll(p.locator(VIEWPORT))
    .read()
    .then((s) => s.clientHeight);
  for (let top = 0; top < 40 * step; top += step) {
    await setScrollTop(p, top);
    if ((await collapsed.count()) > 0) return;
  }
  throw new Error('no collapsed row rendered in the first 40 viewports');
}

async function wheel(p: UiPage, steps: number, deltaY: number): Promise<void> {
  const box = (await p.locator(VIEWPORT).boundingBox())!;
  await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  for (let i = 0; i < steps; i++) await p.mouse.wheel(0, deltaY);
  await frames(p);
}

/** The subject of the selected row, scrolling the list until that row is rendered. */
async function selectedSubject(p: UiPage): Promise<string | null> {
  return webEval(p, async () => {
    const viewport = document.querySelector<HTMLElement>(
      '[data-testid="grid-host"] .slick-viewport-top.slick-viewport-left',
    );
    if (!viewport) return null;
    const frame = () => new Promise<void>((done) => requestAnimationFrame(() => done()));
    const find = () =>
      document.querySelector(
        '[data-testid="grid-host"] .slick-row[aria-selected="true"] [data-testid="message-subject"]',
      )?.textContent ?? null;
    const first = find();
    if (first !== null) return first;
    for (let top = 0; top <= viewport.scrollHeight; top += viewport.clientHeight) {
      viewport.scrollTop = top;
      await frame();
      await frame();
      const found = find();
      if (found !== null) return found;
    }
    return null;
  });
}

const refsRequests = async (p: UiPage) =>
  (await gitStreamRequests(p)).filter((m) => m === 'refs.list').length;

test('rows stay painted through scroll, click and Show more, collapsed or not', async ({
  relaunch,
}) => {
  const page = await openGraph(relaunch, {
    opens: [
      pageChunks(HISTORY, 0, PAGE_SIZE, false),
      pageChunks(HISTORY, PAGE_SIZE, HISTORY_ROWS, true),
    ],
  });
  const errors = trackErrors(page);
  expect(await gridProblems(page)).toEqual([]);

  await page.locator('[data-testid="graph-collapse-toggle"]').click();
  await expect.poll(() => hostRowCount(page)).toBe(String(PAGE_SIZE));
  expect(await gridProblems(page, PAGE_SIZE)).toEqual([]);

  await wheel(page, 20, 3000);
  expect(await gridProblems(page, PAGE_SIZE)).toEqual([]);
  await wheel(page, 20, -3000);
  expect(await gridProblems(page, PAGE_SIZE)).toEqual([]);

  await page
    .locator(`${GRID} ${part('grid-row')}[data-row="3"] ${part('grid-cell-message')}`)
    .first()
    .click();
  expect(await gridProblems(page, PAGE_SIZE)).toEqual([]);

  await loadButton(page).click();
  await expect(loadButton(page)).toHaveCount(0);
  await expect.poll(() => hostRowCount(page)).toBe(String(HISTORY_ROWS));
  await setScrollTop(page, 'end');
  expect(await gridProblems(page, HISTORY_ROWS)).toEqual([]);

  await setScrollTop(page, 0);
  await page.locator('[data-testid="graph-collapse-toggle"]').click();
  await expect(subjectOf(page, 14)).toHaveText('commit 14');
  for (let row = 0; row < 15; row++) await expect(subjectOf(page, row)).toHaveText(`commit ${row}`);
  expect(await gridProblems(page)).toEqual([]);
  expect(errors).toEqual([]);
});

test('refs that run ahead of the graph keep the list, then the refresh adds the new commit', async ({
  relaunch,
}) => {
  const page = await openGraph(relaunch, {
    opens: [
      pageChunks(HISTORY, 0, PAGE_SIZE, false),
      pageChunks(rewalkRows(true, PAGE_SIZE), 0, PAGE_SIZE + 1, false),
    ],
    refs: { __sequence: [refsList(historySha(0)), refsList(HEAD_NEXT_SHA)] },
  });
  const errors = trackErrors(page);
  await setScrollTop(page, 3000);
  await expect.poll(() => snapshot(page).then((s) => s.scrollTop)).toBe(3000);
  await freezeClock(page);
  const before = await snapshot(page);
  expect(await gridProblems(page)).toEqual([]);
  const refsBefore = await refsRequests(page);

  await gitStreamEmit(page, 'repo.changed', { repoId: PORT_REPO.repoId, kind: 'refsChanged' });
  await expect.poll(() => refsRequests(page)).toBeGreaterThan(refsBefore);
  // The clock is frozen, so no frame fires by itself: two are run by hand.
  await page.clock.runFor(32);
  expect(await snapshot(page)).toEqual(before);
  expect(await gridProblems(page)).toEqual([]);

  const refreshesBefore = (await gitStreamRequests(page)).filter(
    (m) => m === 'graph.refresh',
  ).length;
  await runCoalesceWindow(page);
  await expect
    .poll(async () => (await gitStreamRequests(page)).filter((m) => m === 'graph.refresh').length)
    .toBe(refreshesBefore + 1);
  await expect(refreshButton(page)).not.toHaveAttribute('aria-busy', 'true');
  await page.clock.resume();
  const after = await snapshot(page);
  expect(after.rowCount).toBe(String(Number(before.rowCount) + 1));
  expect(after.subjects[0]).toBe(before.subjects[0]);
  await expect.poll(() => gridProblems(page)).toEqual([]);
  await setScrollTop(page, 0);
  await expect(subjectOf(page, 0)).toHaveText('head moved');
  expect(errors).toEqual([]);
});

test('a refresh keeps the list until the re-walked history lands', async ({ relaunch }) => {
  const page = await openGraph(relaunch, {
    opens: [
      pageChunks(HISTORY, 0, PAGE_SIZE, false),
      pageChunks(HISTORY, PAGE_SIZE, HISTORY_ROWS, true),
      pageChunks(HISTORY, 0, HISTORY_ROWS, true),
    ],
    holdOpen: 2,
    holdAfter: 1,
  });
  const errors = trackErrors(page);
  await loadButton(page).click();
  await expect(loadButton(page)).toHaveCount(0);
  // The button goes once the last page lands, before its relayout publishes; snapshotting then
  // caught the first page's plan.
  await expect.poll(() => hostRowCount(page)).toBe('1802');
  await setScrollTop(page, 4000);
  const before = await snapshot(page);
  expect(await gridProblems(page)).toEqual([]);

  await refreshButton(page).click();
  await expect.poll(() => gitStreamDelivered(page, 2)).toBe(1);
  await frames(page);
  expect(await snapshot(page)).toEqual(before);
  expect(await gridProblems(page)).toEqual([]);

  await gitStreamRelease(page);
  await expect(refreshButton(page)).not.toHaveAttribute('aria-busy', 'true');
  await frames(page);
  const after = await snapshot(page);
  expect(after.rowCount).toBe(before.rowCount);
  expect(after.scrollTop).toBe(before.scrollTop);
  expect(await gridProblems(page)).toEqual([]);
  expect(errors).toEqual([]);
});

// Races the browser's layout worker; GPUI lays the graph out in place.
test('a relayout that races a scroll and a click leaves the rows painted and the click on its row', async ({
  relaunch,
}) => {
  const page = await openGraph(relaunch, {
    opens: [pageChunks(HISTORY, 0, PAGE_SIZE, false)],
    probeLayout: true,
  });
  const errors = trackErrors(page);
  const toggle = page.locator('[data-testid="graph-collapse-toggle"]');

  async function race(depth: number, trigger: () => Promise<void>): Promise<void> {
    const replies = await layoutReplies(page);
    await armAfterLayout(page, depth, { scrollBy: -400 });
    await trigger();
    await expect.poll(() => layoutReplies(page)).toBeGreaterThan(replies);
    await frames(page);
    expect(await gridProblems(page), `depth ${depth}`).toEqual([]);
    const clicked = await raceSubject(page);
    expect(clicked, `depth ${depth}: the action found a commit row`).toEqual(expect.any(String));
    expect(await selectedSubject(page), `depth ${depth}`).toBe(clicked);
  }

  for (const depth of [0, 1, 2, 3]) {
    await scrollToCollapsedRow(page);
    await race(depth, () =>
      page.locator(`${GRID} [data-testid="graph-collapsed-row"]`).first().click(),
    );
    await setScrollTop(page, 3000);
    await race(depth, () => toggle.click());
    await setScrollTop(page, 3000);
    await race(depth, () => toggle.click());
  }
  expect(errors).toEqual([]);
});
