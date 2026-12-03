/**
 * The cursor-line blame request lifecycle, extracted from `blameAnnotation.ts` so a second renderer
 * (the status-bar widget) shares one request. Cursor-line trigger, dedupe on the line (not the
 * column), 150 ms debounce, an `AbortController` per request, a per-mount cache and invalidation
 * (the source's `onStale`, a model content change). One controller per editor, over a `BlameSource`
 * (`blameSource.ts`), created by `useInlineBlame.ts` for `RepoFileView.vue`, `useDiffEditor.ts` and
 * `AdeFileViewer.vue`. `blameAnnotation.ts` keeps the Monaco decoration/hover/reveal rendering.
 */
import { t } from '@theme/i18n';
import { useDebounceFn } from '@vueuse/core';
import { formatAbsoluteUtc, formatAgeCompact } from '@workbench/behaviour/format';
import { TIMING } from '@workbench/behaviour/timing';
import { type ShallowRef, shallowRef } from 'vue';
import type { BlameResult, BlameSource } from './blameSource';

type CodeEditor = import('monaco-editor').editor.IStandaloneCodeEditor;

/** `blame.line`'s sentinel for a line not in any commit yet (an unstaged edit): the literal
 *  `porcelain.UncommittedBlameSHA` and `blameState.ts`'s `UNCOMMITTED_BLAME_SHA` carry. A third copy
 *  because neither is importable here (Go; the extension's `blameState.ts` is another bundle);
 *  `blame.go` prefers it to a boolean the wire lacks. */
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

/** Everything the controller needs off a Monaco editor — narrowed so a test can satisfy it
 *  without an editor (and without importing monaco-editor at all). */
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

/** Injected text must be a single line (Monaco's own `InjectedTextOptions.content` doc comment) —
 *  a commit subject can't itself contain a newline after `--line-porcelain`, but this normalises
 *  whitespace and clamps length anyway rather than trusting that, so a pathological subject can
 *  never push the horizontal scrollbar out. */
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

/** `<author>, <age> · <subject>` — today's inline annotation text, verbatim. */
export function blameLineText(state: Extract<BlameLineState, { kind: 'resolved' }>): string {
  const subject = clampSubject(state.summary);
  const age = formatAgeCompact(state.authorTimeSeconds);
  return subject.length > 0
    ? t('space.repo.blame.line.label', { author: state.author, when: age, subject })
    : t('common.commaPair.label', { first: state.author, second: age });
}

/** The tooltip parts: the clamped subject (or a no-message placeholder), author and absolute date. */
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

/** Resolves `blame.line` for the cursor's current line, debounced/cached/cancelled, and publishes
 *  the result to `state`. Call once per consuming mount; `dispose()` on unmount. Owns `deps.source`
 *  and disposes it. */
export function createBlameLineController(deps: BlameLineControllerDeps): BlameLineController {
  let disposed = false;
  const { source } = deps;
  const state = shallowRef<BlameLineState>({ kind: 'none' });

  // Dedupe on the line, not the column (a horizontal cursor move must not re-fire) — mirrors
  // `blameWidget.ts`'s own `lastLineKey`, minus its `isDirty` half: this view is
  // readOnly/domReadOnly and nothing in this app writes its model, so the buffer is always the
  // saved file — the dirty-buffer state is structurally absent here, not skipped.
  let lastLine: number | undefined;
  let inFlight: AbortController | undefined;
  // Per-mount cache: (path, line) is stable until the source goes stale or the model content
  // changes. A cached `null` is a resolved miss (untracked path, line past EOF, a real RPC error),
  // not retried per revisit.
  //
  // Capped: holding the down-arrow through a huge file would grow it to one entry per line. A Map's
  // insertion order doubles as recency (touch = delete then re-insert), so `cache.keys().next()` is
  // the least recently touched. A few thousand far exceeds the few hundred lines a session visits.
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

  // useDebounceFn replaces the hand-rolled clearTimeout/setTimeout pair this used to be —
  // resolveDebounced.cancel() below is cancelPending()'s own equivalent of the old clearTimeout.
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
      // Failure is silence — from the reader's own vantage this is an ordinary file.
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
      // An ABORTED request (cancelPending's abort, or a fresh resolveLine for a later line) is not
      // a resolved miss: a cached `null` means untracked/past EOF/RPC error, not "did not wait".
      // Caching it left lines blame-less forever when arrowing faster than responses land.
      if (!controller.signal.aborted) touchCache(line, null);
      if (line === lastLine) paint(line, null);
    } finally {
      // Cleared on every settle, not left pointing at a settled controller, so a later
      // cancelPending() can tell a live request from a finished one. Guarded by identity in case a
      // second resolveLine starts before this one's finally runs.
      if (inFlight === controller) inFlight = undefined;
    }
  }

  function refresh(): void {
    const line = deps.cursor.getPosition()?.lineNumber;
    // The `line === lastLine` early return must precede cancelPending: a same-line cursor move
    // (horizontal arrow, column click, reveal-selection) would cancel the request running for this
    // line, and since lastLine already equalled line nothing restarted it, so no annotation ever
    // appeared. A horizontal cursor move must not re-fire.
    if (line === undefined || line === lastLine) return;
    cancelPending();
    lastLine = line;

    const cached = cache.get(line);
    if (cached !== undefined) {
      touchCache(line, cached); // rule 2's own re-resolving-refreshes-recency, mirrored on read too.
      paint(line, cached);
      return;
    }
    paint(line, null); // clear any stale state from the previous line while this one resolves.
    void resolveDebounced(line);
  }

  const cursorSub = deps.cursor.onDidChangeCursorPosition(() => refresh());

  // Clearing `lastLine` before `refresh()` re-triggers it even though the cursor hasn't moved.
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
