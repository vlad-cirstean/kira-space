import type { Page } from '@playwright/test';
import { contract } from '../../ui/support/contract';
import { expect } from '../fixtures';
import type { MobileServer } from './mockServer';

/** The id the flow test gave a task on the task-detail board. */
export const idOf = (title: string): string =>
  contract<{ tasks: { id: string; title: string }[] }>(
    'mobile-task',
    'http:GET /api/ade/board#task-detail',
  ).tasks.find((x) => x.title === title)?.id ?? '';

/** Opens a task screen by route; the flow test only orders these tasks, so they sit on Later. */
export async function openTaskByRoute(page: Page, serverUrl: string, title: string): Promise<void> {
  await page.goto(`${serverUrl}task/${encodeURIComponent(idOf(title))}`);
  await expect(page.locator('[data-testid="task-title"]')).toHaveText(title);
}

type OrchestratorBoard = {
  tasks: { id: string; orchestrator: { state: string; waiting: number } }[];
};

/** The task-detail board with one task's orchestrator state and waiting count set. */
export function boardWith(title: string, state: string, waiting = 0): OrchestratorBoard {
  const b = structuredClone(
    contract<OrchestratorBoard>('mobile-task', 'http:GET /api/ade/board#task-detail'),
  );
  for (const task of b.tasks) {
    if (task.id === idOf(title)) task.orchestrator = { ...task.orchestrator, state, waiting };
  }
  return b;
}

/** A paired phone with write access, no agent input, showing `board`. */
export function pairedWithBoard(server: MobileServer, board: unknown): void {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
  server.state.replies.board = board;
}

/** POSTs the phone sent to `path`, with their body and idempotency key. */
export const posts = (
  server: { state: { requests: { method: string; path: string; body: string; key: string }[] } },
  path: string,
) => server.state.requests.filter((r) => r.method === 'POST' && r.path === path);
