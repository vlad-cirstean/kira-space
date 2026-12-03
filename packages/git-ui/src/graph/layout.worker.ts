/** Stateless, so two repositories' layouts never mix; typed against a local `WorkerScope` since
 * `DOM` and `webworker` libs cannot share a program. */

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
