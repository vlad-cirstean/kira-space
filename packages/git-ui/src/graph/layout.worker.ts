/** Thin on purpose: the frontier is threaded through each request and response, never held
 * here, so two repositories' layouts never see each other.
 * Typed against a narrow local `WorkerScope`: `lib` is `DOM`, and TypeScript cannot have `DOM` and
 * `webworker` in one program. */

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
