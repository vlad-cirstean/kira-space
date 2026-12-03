import { createParseClient } from './client';

/**
 * App-wide parse worker client, started on first `run`. The `new URL` form (not `?worker`) stays
 * loadable under `bun test`.
 */
export const parseClient = createParseClient(
  () => new Worker(new URL('./parse.worker.ts', import.meta.url), { type: 'module' }),
);
