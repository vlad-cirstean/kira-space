/**
 * The module worker side of layout: receives one `LayoutRequest`, calls the pure `layoutAppend`, and
 * posts back a `LayoutResponse` with the new chunk's buffers transferred. Deliberately thin: the
 * frontier this worker receives on each request and returns in each response is threaded through,
 * never held here (`layoutClient.ts` owns its lifecycle), as `core/graph/types.ts` notes: a frontier
 * is "returned rather than kept in module state so two repositories' layouts never see each other".
 * Pure per message means `reset()` needs no message to this worker.
 *
 * Typed against a narrow local `WorkerScope` rather than lib "webworker"'s ambient
 * `DedicatedWorkerGlobalScope`: `packages/ui/tsconfig.json`'s `lib` is `DOM`, and TypeScript cannot
 * have both `DOM` and `webworker` active in one program (incompatible globals). `MessageEvent`/
 * `Transferable`, the only worker-specific types needed, are already part of `DOM`.
 */

import type { LayoutRequest, LayoutResponse } from '@kira/git-core';
import { layoutAppend, layoutTransferList } from '@kira/git-core';

interface WorkerScope {
  onmessage: ((event: MessageEvent<LayoutRequest>) => void) | null;
  postMessage(message: LayoutResponse, transfer: readonly Transferable[]): void;
}

const scope = self as unknown as WorkerScope;

scope.onmessage = (event) => {
  const { sequence, input, frontier } = event.data;
  const { chunk, frontier: nextFrontier } = layoutAppend(input, frontier);
  const response: LayoutResponse = { sequence, chunk, frontier: nextFrontier };
  scope.postMessage(response, layoutTransferList(chunk));
};
