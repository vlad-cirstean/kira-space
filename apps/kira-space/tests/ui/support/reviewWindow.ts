import type { UiPage } from '@workbench/testing/ui/driver/api';
import type { reviewTest } from '../fixtures';
import { adeFixture, adeV2Control } from './adeV2';
import { IPC } from './ipcChannels';
import type { ControlSnapshot } from './types';

// Shared by review window UI and visual specs: the review window on the fixture board.

const t = (id: string) => `[data-testid="${id}"]`;
const target = adeFixture<{ gitRepoId: string; branch: string }>('review-target');

/** Stub for a review window open that moves no agent. */
export const OPEN: ControlSnapshot = {
  channel: IPC.adeTaskOpenReviewWindow,
  response: { opened: true, agentMoved: false },
};

export type Wire = Record<string, unknown>;

const SHA = 'a'.repeat(40);
function comment(id: number, over: Wire = {}): Wire {
  return {
    id: String(id),
    path: 'src/billing.ts',
    range: { start: 10 * id, end: 10 * id },
    body: `Comment ${id}`,
    anchor: 'exact',
    anchorSha: SHA,
    createdAt: 1_790_036_500_000,
    kind: 'change',
    state: 'open',
    replies: [],
    sentAt: null,
    origin: 'user',
    ...over,
  };
}
const ANSWERED = [
  comment(1, {
    state: 'addressed',
    replies: [{ id: 'r1', author: 'agent', body: 'Renamed to chargeFor.', at: 1 }],
    sentAt: 1,
  }),
  comment(2, {
    kind: 'question',
    state: 'addressed',
    replies: [{ id: 'r2', author: 'agent', body: 'The API returns cents.', at: 1 }],
    sentAt: 1,
  }),
  comment(3),
];
const GIT = (comments: Wire[], listed?: unknown) => ({
  repoId: target.gitRepoId,
  extraResults: {
    'review.resolveBase': {
      branch: 'feat/billing-dashboard',
      base: 'main',
      reason: 'override',
      range: { kind: 'ready', commitCount: 3 },
      candidates: [],
    },
    'review.files': { branchTip: SHA, mergeBase: 'b'.repeat(40), files: [] },
    'review.session.load': null,
    'review.comment.list': listed ?? { at: SHA, comments },
    'review.comment.remove': { removed: true },
    'repo.open': null,
  },
});

export async function openWindow(
  relaunch: Parameters<Parameters<typeof reviewTest>[2]>[0]['relaunch'],
  comments: Wire[] = ANSWERED,
  extra: readonly ControlSnapshot[] = [],
  listed?: unknown,
): Promise<{ page: UiPage; control: Awaited<ReturnType<typeof relaunch>>['control'] }> {
  const { window: page, control } = await relaunch({
    control: adeV2Control([{ channel: IPC.adeTaskReviewWindowTarget, response: target }, ...extra]),
    gitStream: GIT(comments, listed),
  });
  await page.locator(t('ade-review-forward-bar')).waitFor();
  return { page, control };
}
