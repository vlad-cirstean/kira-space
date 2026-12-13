import type { LogChunk, LogPage } from './wire';

/** A longer run drops its oldest chunks, bounding the cache. */
const LOG_RETAIN_CHARS = 2_000_000;

export function appendChunks(page: LogPage, chunks: LogPage['chunks']): LogPage {
  const last = page.chunks.at(-1)?.seq ?? page.nextSeq - 1;
  const fresh = chunks.filter((c) => c.seq > last);
  if (!fresh.length) return page;
  let merged = [...page.chunks, ...fresh];
  let truncated = page.truncated;
  let size = merged.reduce((n, c) => n + c.text.length, 0);
  let drop = 0;
  // The newest chunk always stays, however large.
  while (size > LOG_RETAIN_CHARS && drop < merged.length - 1) {
    size -= (merged[drop] as LogChunk).text.length;
    drop++;
  }
  if (drop > 0) {
    merged = merged.slice(drop);
    truncated = true;
  }
  return { ...page, chunks: merged, truncated, nextSeq: (fresh.at(-1)?.seq ?? last) + 1 };
}
