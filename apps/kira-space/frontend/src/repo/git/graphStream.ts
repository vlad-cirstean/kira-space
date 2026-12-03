/**
 * Graph data plane: one lazily opened `gitgraph` stream carrying every `graph.stream` of the
 * window; a closed stream drops the plane.
 */
import {
  createGraphPlane,
  createStreamChannel,
  type GraphPlane,
  type StreamChunkOf,
  type StreamParamsOf,
} from '@kira/git-ipc';
import { windowKey } from '@workbench/bridge/rpc';
// tsconfig maps this specifier to @wailsio/runtime's types (see bridge/port.ts); tests/unit cannot,
// as it breaks Bun's mock.module, so suppress-if-present.
// biome-ignore lint/suspicious/noTsIgnore: an "unused directive" kind fails where this resolves fine (see comment above)
// @ts-ignore
import { Stream } from '/wails/runtime.js';
import { gitWindowReady } from './boundGit';

let plane: GraphPlane | undefined;

function dial(): GraphPlane {
  const channel = createStreamChannel(Stream('gitgraph'));
  const next = createGraphPlane(channel);
  channel.onClose(() => {
    if (plane === next) plane = undefined;
  });
  plane = next;
  return next;
}

/**
 * Streams the graph rows of `params.repoId` on this window's connection, which must hold the repo.
 * Waits for the window reset.
 */
export async function streamGraph(
  params: StreamParamsOf<'graph.stream'>,
  onChunk: (chunk: StreamChunkOf<'graph.stream'>) => void | Promise<void>,
  signal?: AbortSignal,
): Promise<void> {
  await gitWindowReady();
  return (plane ?? dial()).stream(windowKey, params, onChunk, signal);
}
