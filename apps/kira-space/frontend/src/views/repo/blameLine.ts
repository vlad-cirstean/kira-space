/**
 * Cursor-line blame lifecycle shared by the inline annotation and status-bar widget: debounce,
 * abort, cache, invalidation.
 */
import { t } from '@theme/i18n';
import { useDebounceFn } from '@vueuse/core';
import { formatAbsoluteUtc, formatAgeCompact } from '@workbench/behaviour/format';
import { TIMING } from '@workbench/behaviour/timing';
import { type ShallowRef, shallowRef } from 'vue';
import type { BlameResult, BlameSource } from './blameSource';

type CodeEditor = import('monaco-editor').editor.IStandaloneCodeEditor;

/**
 * `blame.line` sentinel for a line in no commit yet; third copy of the Go constant, not importable
 * here.
 */
const UNCOMMITTED_BLAME_SHA = '0000000000000000000000000000000000000000';

export type BlameLineState =
  | { readonly kind: 'none' }
  | { readonly kind: 'uncommitted'; readonly line: number }
  | {
      readonly kind: 'resolved';
      readonly line: number;
      readonly sha: string;
      readonly author: string;
      readonly authorTimeSeconds: number;
      readonly summary: string;
    };

/** Editor surface the controller needs, narrowed so tests need no Monaco. */
type BlameCursorSource = Pick<CodeEditor, 'getPosition' | 'onDidChangeCursorPosition'>;

export interface BlameLineControllerDeps {
  readonly source: BlameSource;
  readonly cursor: BlameCursorSource;
}

export interface BlameLineController {
  readonly state: ShallowRef<BlameLineState>;
  /** Clears the cache and re-resolves the cursor line. */
  invalidate(): void;
  /** Also disposes `deps.source`. */
  dispose(): void;
}

/**
 * Injected text must be one line: normalise whitespace and clamp length so a commit subject never
 * widens the scrollbar.
 */
function clampSubject(summary: string): string {
  const normalized = summary.replace(/\s+/g, ' ').trim();
  return normalized.length > 120 ? `${normalized.slice(0, 119)}…` : normalized;
}

function toState(line: number, result: BlameResult | null): BlameLineState {
  if (!result) return { kind: 'none' };
  if (result.sha === UNCOMMITTED_BLAME_SHA) return { kind: 'uncommitted', line };
  return {
    kind: 'resolved',
    line,
    sha: result.sha,
    author: result.author,
    authorTimeSeconds: result.authorTimeSeconds,
    summary: result.summary,
  };
}

/** Inline annotation text: `<author>, <age> · <subject>`. */
export function blameLineText(state: Extract<BlameLineState, { kind: 'resolved' }>): string {
  const subject = clampSubject(state.summary);
  const age = formatAgeCompact(state.authorTimeSeconds);
  return subject.length > 0
    ? t('space.repo.blame.line.label', { author: state.author, when: age, subject })
    : t('common.commaPair.label', { first: state.author, second: age });
}

/** Tooltip parts: clamped subject or placeholder, author, absolute date. */
export function blameLineTooltip(state: Extract<BlameLineState, { kind: 'resolved' }>): {
  subject: string;
  author: string;
  date: string;
} {
  const subject = clampSubject(state.summary);
  return {
    subject: subject.length > 0 ? subject : t('space.repo.blame.noMessage.label'),
    author: state.author,
    date: formatAbsoluteUtc(state.authorTimeSeconds),
  };
}

/** Resolves `blame.line` for the cursor line and publishes to `state`; `dispose()` on unmount. */
export function createBlameLineController(deps: BlameLineControllerDeps): BlameLineController {
  let disposed = false;
  const { source } = deps;
  const state = shallowRef<BlameLineState>({ kind: 'none' });

  // Dedupe on line, not column; no `isDirty` half since the buffer is always the saved file.
  let lastLine: number | undefined;
  let inFlight: AbortController | undefined;
  // Per-mount cache; a cached `null` is a resolved miss, not retried. Capped, with insertion order
  // as recency.
  const CACHE_LIMIT = 2000;
  const cache = new Map<number, BlameResult | null>();

  function touchCache(line: number, value: BlameResult | null): void {
    cache.delete(line);
    cache.set(line, value);
    if (cache.size <= CACHE_LIMIT) return;
    const oldest = cache.keys().next().value;
    if (oldest !== undefined) cache.delete(oldest);
  }

  function paint(line: number, result: BlameResult | null): void {
    if (disposed) return;
    state.value = toState(line, result);
  }

  const resolveDebounced = useDebounceFn((line: number) => resolveLine(line), TIMING.search);

  function cancelPending(): void {
    resolveDebounced.cancel();
    inFlight?.abort();
    inFlight = undefined;
  }

  async function resolveLine(line: number): Promise<void> {
    try {
      await source.ready;
    } catch {
      // Failure is silence: an ordinary file from the reader's view.
      if (line === lastLine) paint(line, null);
      return;
    }
    if (disposed || line !== lastLine) return;

    const controller = new AbortController();
    inFlight = controller;
    try {
      const result = await source.line(line, controller.signal);
      touchCache(line, result);
      if (line === lastLine) paint(line, result);
    } catch {
      // An aborted request is not a resolved miss: caching it left lines blame-less when arrowing
      // fast.
      if (!controller.signal.aborted) touchCache(line, null);
      if (line === lastLine) paint(line, null);
    } finally {
      // Cleared on settle, guarded by identity, so cancelPending() tells live from finished.
      if (inFlight === controller) inFlight = undefined;
    }
  }

  function refresh(): void {
    const line = deps.cursor.getPosition()?.lineNumber;
    // The `line === lastLine` return must precede cancelPending: a same-line move would cancel the
    // request and nothing restarts it.
    if (line === undefined || line === lastLine) return;
    cancelPending();
    lastLine = line;

    const cached = cache.get(line);
    if (cached !== undefined) {
      touchCache(line, cached); // refresh recency on read too.
      paint(line, cached);
      return;
    }
    paint(line, null); // clear stale state while this line resolves.
    void resolveDebounced(line);
  }

  const cursorSub = deps.cursor.onDidChangeCursorPosition(() => refresh());

  // Clearing `lastLine` first makes `refresh()` re-trigger on an unmoved cursor.
  function invalidate(): void {
    cache.clear();
    lastLine = undefined;
    refresh();
  }

  const unsubscribeStale = source.onStale(invalidate);

  refresh();

  return {
    state,
    invalidate,
    dispose(): void {
      disposed = true;
      cancelPending();
      cursorSub.dispose();
      unsubscribeStale();
      source.dispose();
    },
  };
}
