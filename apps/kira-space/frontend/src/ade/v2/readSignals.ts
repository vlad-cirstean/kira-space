import type { QueryClient } from '@tanstack/vue-query';
import { type BoardChange, invalidateTaskFamily } from './boardEvent';
import { appendChunks, mergeRuns } from './pushMerge';
import {
  boardKey,
  changeRequestsKey,
  historyKey,
  logKey,
  panelForwardPrefix,
  runSandboxKey,
  sessionsKey,
  timelinePrefix,
  workflowsKey,
} from './readQueries';
import { createRefetchGate } from './refetchGate';
import type { Board, LogEvent, LogPage, RunsChangedEvent } from './wire';

/** Where read-side pushes come from: Wails events on desktop, server-sent events on the phone; each
 * `on*` subscribes and returns its unsubscribe. */
export interface AdeSignalSource {
  /** The payload arrives normalized (`normalizeBoardEvent`); a push without one reads as all
   * changed. */
  onBoard(cb: (change: BoardChange) => void): () => void;
  onWorkflows(cb: () => void): () => void;
  onSessions(cb: () => void): () => void;
  onRuns(cb: (event: RunsChangedEvent) => void): () => void;
  onLog(cb: (event: LogEvent) => void): () => void;
}

/** Shared cache upkeep for the read queries: a board push re-reads board and PR facts
 * (single-flight; PR facts only when refs changed); a sessions push re-reads the list
 * single-flight, a workflows push its list; runs merge into the board; logs append. */
export function installAdeReadSignals(queryClient: QueryClient, source: AdeSignalSource): void {
  const boardGate = createRefetchGate(queryClient, boardKey);
  const changeRequestsGate = createRefetchGate(queryClient, changeRequestsKey);
  const sessionsGate = createRefetchGate(queryClient, sessionsKey);
  const historyGate = createRefetchGate(queryClient, historyKey);
  source.onBoard((change) => {
    boardGate.signal();
    if (change.refs) changeRequestsGate.signal();
    if (change.history) historyGate.signal();
    invalidateTaskFamily(queryClient, panelForwardPrefix, change);
    invalidateTaskFamily(queryClient, timelinePrefix, change);
  });
  source.onWorkflows(() => {
    void queryClient.invalidateQueries({ queryKey: workflowsKey, exact: true });
  });
  source.onSessions(() => {
    sessionsGate.signal();
    void queryClient.invalidateQueries({ queryKey: panelForwardPrefix });
    void queryClient.invalidateQueries({ queryKey: [...runSandboxKey, 'session'] });
  });
  source.onRuns((event) => {
    queryClient.setQueryData<Board>(boardKey, (board) => (board ? mergeRuns(board, event) : board));
    for (const run of event.runs) {
      if (run.sandbox) {
        void queryClient.invalidateQueries({ queryKey: [...runSandboxKey, run.id], exact: true });
      }
    }
  });
  source.onLog((event) => {
    queryClient.setQueryData<LogPage>(logKey(event.kind, event.id), (page) =>
      page ? appendChunks(page, event.chunks) : page,
    );
  });
}
