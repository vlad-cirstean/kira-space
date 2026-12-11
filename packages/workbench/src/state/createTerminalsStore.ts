import { base64ToBytes } from '@shared/domain/base64';
import { canonicalPath } from '@shared/domain/path';
import type { TerminalLaunchKind } from '@shared/domain/tabs';
import type { TerminalEvent } from '@shared/protocol/events';
import { t } from '@theme/i18n';
import { promiseTimeout } from '@vueuse/core';
import { defineStore } from 'pinia';
import { reactive, toRaw } from 'vue';
import { TIMING } from '../behaviour/timing';
import { errorText, toCodedError } from '../bridge/codedError';
import { fireAndForget } from '../bridge/fireAndForget';
import { logError } from '../bridge/log';
import type { TabTerminalPayload, TerminalAdopt, TerminalHold } from '../bridge/wireTypes';
import type { TerminalFileLinks } from '../terminal/terminalRenderer';
import { loadTerminalRenderer } from '../terminal/terminalRendererLoader';
import { createOrderedWriter } from './orderedWrites';

// Two instances: the app's terminals and the Docker exec terminals (`storeId: 'docker-exec'`);
// parameterized over `control`, `storeId` and the optional hold/adopt/release and `fileLinks`.

export interface TerminalSession {
  readonly tabId: string;
  readonly codeRepoId: string;
  readonly cwd: string; // absolute, already canonical
  readonly command: string; // '' means a plain login shell
  status: 'starting' | 'running' | 'exited' | 'failed';
  exitCode: number | null;
  error: string | null;
  shell: string;
}

// Output arriving before a sink attaches (headless session, renderer chunk loading) is queued here;
// bounded per tab, oldest dropped past `DRAIN_LIMIT_BYTES`.
const DRAIN_LIMIT_BYTES = 256 * 1024;
interface Drain {
  chunks: Uint8Array[];
  bytes: number;
}

function bytesToBase64(bytes: Uint8Array): string {
  let bin = '';
  for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
  return btoa(bin);
}

/** The bound-call subset this store needs, composed into the app's `control`. */
export interface TerminalsControl {
  terminalDefaultCwd(): Promise<{ path: string }>;
  onTerminal(cb: (event: TerminalEvent) => void): () => void;
  terminalOpen(
    terminalId: string,
    cwd: string,
    cols: number,
    rows: number,
    command?: string,
    launchKind?: TerminalLaunchKind,
    scriptId?: string,
    launchToken?: string,
  ): Promise<{ shell: string }>;
  terminalWrite(terminalId: string, data: string): Promise<void>;
  terminalResize(terminalId: string, cols: number, rows: number): Promise<void>;
  terminalClose(terminalId: string): Promise<void>;
  /** Tab move (Kira Space only; absent in Docker exec). */
  terminalHold?(terminalId: string): Promise<TerminalHold>;
  terminalAdopt?(terminalId: string): Promise<TerminalAdopt>;
  /** Takes a terminal no window owns (an agent reattached after a restart). */
  terminalClaim?(terminalId: string): Promise<TerminalAdopt>;
  terminalRelease?(terminalId: string): Promise<void>;
}

/** What a terminal tab needs to be re-created in the window it moves to. */
export interface AdoptedTerminalTab {
  tabId: string;
  codeRepoId: string;
  cwd: string;
  command: string;
  launchKind: TerminalLaunchKind;
}

const encoder = new TextEncoder();

export interface TerminalsStoreOptions {
  /** The live "Data font" setting, read when a headless session's xterm is created. */
  appearance(): { fontFamily: string; fontSize: number };
  /** Opens a terminal link in the OS browser, read when a headless session's xterm is created. */
  openExternal(url: string): Promise<void>;
  /** Pinia store id; a second terminals store (Docker exec) needs its own. */
  storeId?: string;
  /** File-path links; set only where Kira Space can open them. */
  fileLinks?: TerminalFileLinks;
}

export function createTerminalsStore(control: TerminalsControl, options: TerminalsStoreOptions) {
  return defineStore(options.storeId ?? 'terminals', () => {
    // Unscoped-launch default: the user's home directory, resolved in Go and hydrated once at boot;
    // '' means not hydrated, so callers disable launch.
    const terminalDefaults = reactive({ cwd: '' });

    async function hydrateTerminalDefaults(): Promise<void> {
      const { path } = await control.terminalDefaultCwd();
      terminalDefaults.cwd = path;
    }

    // `reactive()` on the Map itself: the panel reads a key before any entry exists, and a plain
    // Map makes that read untracked.
    const byTabId = reactive(new Map<string, TerminalSession>());

    const sinks = new Map<string, (bytes: Uint8Array) => void>();
    const drainByTabId = new Map<string, Drain>();
    if (__KIRA_DEBUG_HOOKS__) {
      (window as unknown as Record<string, unknown>).__kiraTerminalDrainBytes = () => {
        let total = 0;
        for (const d of drainByTabId.values()) total += d.bytes;
        return total;
      };
    }

    // Cumulative bytes routed per terminal (event `end`): a move waits for every event sent before
    // it serializes.
    const routedEnd = new Map<string, number>();
    const routedWaiters = new Map<string, { end: number; done: () => void }[]>();
    // Ids whose output is queued until the Adopt answer says where the held bytes end.
    const adopting = new Map<string, { end: number; bytes: Uint8Array }[]>();
    // Source-window screens awaiting the new xterm's sink; written first, exempt from the drain
    // cap.
    const snapshots = new Map<string, string>();

    function noteRouted(tabId: string, end: number): void {
      routedEnd.set(tabId, end);
      const waiters = routedWaiters.get(tabId);
      if (!waiters) return;
      const rest = waiters.filter((w) => {
        if (end < w.end) return true;
        w.done();
        return false;
      });
      if (rest.length > 0) routedWaiters.set(tabId, rest);
      else routedWaiters.delete(tabId);
    }

    function waitRouted(tabId: string, end: number, ms: number): Promise<void> {
      if ((routedEnd.get(tabId) ?? 0) >= end) return Promise.resolve();
      let waiter: { end: number; done: () => void } | undefined;
      const reached = new Promise<void>((done) => {
        waiter = { end, done };
        routedWaiters.set(tabId, [...(routedWaiters.get(tabId) ?? []), waiter]);
      });
      return Promise.race([reached, promiseTimeout(ms)]).finally(() => {
        const rest = (routedWaiters.get(tabId) ?? []).filter((w) => w !== waiter);
        if (rest.length > 0) routedWaiters.set(tabId, rest);
        else routedWaiters.delete(tabId);
      });
    }

    // Resolvers of waitExited, run when the tab's exit event lands.
    const exitWaiters = new Map<string, (() => void)[]>();

    function waitExited(tabId: string, ms: number): Promise<void> {
      // The exit event often reaches the renderer before the hold reply; nothing left to wait for.
      if (byTabId.get(tabId)?.status !== 'running') return Promise.resolve();
      let done: (() => void) | undefined;
      const exited = new Promise<void>((resolve) => {
        done = resolve;
        exitWaiters.set(tabId, [...(exitWaiters.get(tabId) ?? []), resolve]);
      });
      return Promise.race([exited, promiseTimeout(ms)]).finally(() => {
        const rest = (exitWaiters.get(tabId) ?? []).filter((w) => w !== done);
        if (rest.length > 0) exitWaiters.set(tabId, rest);
        else exitWaiters.delete(tabId);
      });
    }

    function appendToDrain(tabId: string, bytes: Uint8Array, bounded = true): void {
      let drain = drainByTabId.get(tabId);
      if (!drain) {
        drain = { chunks: [], bytes: 0 };
        drainByTabId.set(tabId, drain);
      }
      drain.chunks.push(bytes);
      drain.bytes += bytes.byteLength;
      while (bounded && drain.bytes > DRAIN_LIMIT_BYTES && drain.chunks.length > 1) {
        const dropped = drain.chunks.shift();
        if (dropped) drain.bytes -= dropped.byteLength;
      }
    }

    // Routes decoded output to an attached sink or the drain queue; the drain branch checks
    // `byTabId` first, or output after close would leak.
    function routeTerminalData(terminalId: string, bytes: Uint8Array, end = 0): void {
      const queue = adopting.get(terminalId);
      if (queue) {
        queue.push({ end, bytes });
        return;
      }
      const sink = sinks.get(terminalId);
      if (sink) {
        sink(bytes);
      } else if (byTabId.has(terminalId)) {
        appendToDrain(terminalId, bytes);
      }
    }

    function applyTerminalStatus(event: TerminalEvent): void {
      const sess = byTabId.get(event.terminalId);
      if (!sess) return;
      if (event.exited) {
        sess.status = event.error ? 'failed' : 'exited';
        sess.exitCode = event.exitCode ?? null;
        sess.error = event.error || null;
        for (const done of exitWaiters.get(event.terminalId) ?? []) done();
      } else if (sess.status === 'starting') {
        sess.status = 'running';
      }
    }

    // One module-level `control.onTerminal(...)` subscription, installed on first use, routes by
    // `terminalId`.
    let subscribed = false;
    function ensureSubscribed(): void {
      if (subscribed) return;
      subscribed = true;
      control.onTerminal((event) => {
        // Docker exec events carry no `end`.
        const end = typeof event.end === 'number' ? event.end : undefined;
        if (event.data) routeTerminalData(event.terminalId, base64ToBytes(event.data), end);
        if (end !== undefined) noteRouted(event.terminalId, end);
        applyTerminalStatus(event);
      });
    }

    // A headless session gets its xterm now, so the parser keeps terminal modes and scrollback
    // bounds memory; the renderer stays a lazy chunk.
    const lastSize = new Map<string, { cols: number; rows: number }>();

    async function attachHeadlessTerminal(
      tabId: string,
      launchKind: TerminalLaunchKind,
    ): Promise<void> {
      try {
        const renderer = await loadTerminalRenderer();
        if (!byTabId.has(tabId) || sinks.has(tabId)) return;
        renderer.getOrCreateTerminal(
          tabId,
          {
            appearance: options.appearance,
            onTerminalOutput,
            writeTerminal,
            openLink: (url) => void options.openExternal(url),
            linkActivation: 'modifier',
            fileLinks: options.fileLinks,
          },
          lastSize.get(tabId),
          launchKind,
        );
      } catch (err) {
        logError('terminals', `${tabId}: renderer load failed`, err);
      }
    }

    /** A script run that outlived an app update is still on the runner and waits for a window:
     * claims it instead of opening a second process. False when nothing waits (`E_CONTRACT`, the
     * normal case) or the claim failed; the caller then opens as usual. */
    async function claimRunningScript(
      tabId: string,
      codeRepoId: string,
      cwd: string,
      command: string,
      launchKind: TerminalLaunchKind,
    ): Promise<boolean> {
      if (!control.terminalClaim) return false;
      adopting.set(tabId, []);
      void attachHeadlessTerminal(tabId, launchKind);
      try {
        const result = await control.terminalClaim(tabId);
        byTabId.set(tabId, {
          tabId,
          codeRepoId,
          cwd,
          command,
          status: 'running',
          exitCode: null,
          error: null,
          shell: '',
        });
        replayAdopted(tabId, result);
        return true;
      } catch (err) {
        adopting.delete(tabId);
        if (toCodedError(err).code !== 'E_CONTRACT') {
          logError('terminals', `${tabId}: claim failed`, err);
        }
        return false;
      }
    }

    /** Subscribes before `TerminalService.Open` so no output races the subscription
     * (`terminalId` is the tab id); cwd is canonicalized once. */
    async function openTerminalSession(
      tabId: string,
      codeRepoId: string,
      cwd: string,
      cols: number,
      rows: number,
      command = '',
      launchKind: TerminalLaunchKind = 'shell',
      scriptId = '',
      launchToken = '',
    ): Promise<void> {
      ensureSubscribed();
      lastSize.set(tabId, { cols, rows });
      const cwdCanonical = canonicalPath(cwd);
      // Registered before the claim awaits so a mount during it sees a session and opens no second.
      byTabId.set(tabId, {
        tabId,
        codeRepoId,
        cwd: cwdCanonical,
        command,
        status: 'starting',
        exitCode: null,
        error: null,
        shell: '',
      });
      if (
        scriptId !== '' &&
        (await claimRunningScript(tabId, codeRepoId, cwdCanonical, command, launchKind))
      ) {
        return;
      }
      if (!sinks.has(tabId)) void attachHeadlessTerminal(tabId, launchKind);

      try {
        const { shell } = await control.terminalOpen(
          tabId,
          cwdCanonical,
          cols,
          rows,
          command,
          launchKind,
          scriptId,
          launchToken,
        );
        const sess = byTabId.get(tabId);
        if (sess) sess.shell = shell;
      } catch (err) {
        const sess = byTabId.get(tabId);
        if (sess) {
          sess.status = 'failed';
          sess.error = errorText(err);
        }
      }
    }

    // Concurrent bound calls arrive in any order, so keystrokes go one write at a time per tab.
    const writer = createOrderedWriter(
      (tabId, bytes) => control.terminalWrite(tabId, bytesToBase64(bytes)),
      (tabId, err) => logError('terminals', `${tabId}: write failed`, err),
    );

    /** Pass-through: bytes is already the exact sequence to send (`terminalRenderer.ts` picks
     * the encoding); base64 only because the bound call takes it. */
    function writeTerminal(tabId: string, bytes: Uint8Array): void {
      writer.write(tabId, bytes);
    }

    function resizeTerminal(tabId: string, cols: number, rows: number): void {
      lastSize.set(tabId, { cols, rows });
      fireAndForget(control.terminalResize(tabId, cols, rows), 'terminals');
    }

    /** `dropResources` target: kills the pty, drops the session and drain queue. Called for
     * every tab close, so a non-terminal id must miss cheaply. */
    function forget(tabId: string): void {
      byTabId.delete(tabId);
      lastSize.delete(tabId);
      sinks.delete(tabId);
      drainByTabId.delete(tabId);
      routedEnd.delete(tabId);
      for (const done of exitWaiters.get(tabId) ?? []) done();
      exitWaiters.delete(tabId);
      adopting.delete(tabId);
      snapshots.delete(tabId);
      writer.drop(tabId);
    }

    function closeTerminalSession(tabId: string): void {
      if (!byTabId.has(tabId)) return;
      forget(tabId);
      fireAndForget(control.terminalClose(tabId), 'terminals');
    }

    /** The session moved to another window: drop every local trace without killing the pty. */
    function detachTerminalSession(tabId: string): void {
      forget(tabId);
    }

    /** Source side of a tab move: holds a live session's output, waits for every event already
     * sent, then serializes the screen. */
    async function prepareTerminalMove(
      tabId: string,
      opts?: { maxBytes?: number },
    ): Promise<{ payload: TabTerminalPayload; live: boolean }> {
      const sess = byTabId.get(tabId);
      if (!sess) throw new Error('terminal has no session');
      let live = false;
      if (sess.status === 'running') {
        if (!control.terminalHold) throw new Error('terminal move is not supported');
        const held = await control.terminalHold(tabId);
        live = held.live;
        if (live) await waitRouted(tabId, held.end, TIMING.terminalMoveSettle);
        // Not live: the shell exited after this window last saw it running; the target must adopt
        // the recorded exit, not a dead session.
        else await waitExited(tabId, TIMING.terminalMoveSettle);
      }
      const renderer = await loadTerminalRenderer();
      const shot = await renderer.serializeTerminal(tabId, opts?.maxBytes);
      const size = lastSize.get(tabId) ?? { cols: 80, rows: 24 };
      // A terminal Go reports not live is never sent as running, even if no exit event arrived.
      const status = live ? 'running' : sess.status === 'running' ? 'exited' : sess.status;
      return {
        live,
        payload: {
          snapshot: shot?.snapshot ?? '',
          cols: shot?.cols ?? size.cols,
          rows: shot?.rows ?? size.rows,
          status: status === 'starting' ? 'running' : status,
          exitCode: sess.exitCode ?? undefined,
          error: sess.error ?? undefined,
          shell: sess.shell,
        },
      };
    }

    /** Ends a hold after a failed move: Go replays the held bytes here and output resumes. */
    async function releaseTerminalMove(tabId: string): Promise<void> {
      await control.terminalRelease?.(tabId);
    }

    // Writes what the Adopt answer held, then the newer live chunks that arrived meanwhile.
    function replayAdopted(tabId: string, result: TerminalAdopt): void {
      const deliver = (bytes: Uint8Array): void => {
        const sink = sinks.get(tabId);
        if (sink) sink(bytes);
        else appendToDrain(tabId, bytes, false);
      };
      if (result.truncated) {
        const notice = t('workbench.terminal.moveTruncated.status');
        deliver(encoder.encode(`\r\n\x1b[2m${notice}\x1b[0m\r\n`));
      }
      if (result.data) deliver(base64ToBytes(result.data));
      // Live events only note ends this window saw; an idle terminal's next move waits for none.
      noteRouted(tabId, Math.max(routedEnd.get(tabId) ?? 0, result.end));
      for (const chunk of adopting.get(tabId) ?? []) {
        if (chunk.end > result.end) deliver(chunk.bytes);
      }
      adopting.delete(tabId);
      if (result.exited) {
        applyTerminalStatus({
          terminalId: tabId,
          end: result.end,
          exited: true,
          exitCode: result.exitCode,
          error: result.error,
        });
      }
    }

    /** Target side of a tab move: re-creates the session entry, then (live) takes over the
     * output. */
    async function adoptTerminalSession(
      tab: AdoptedTerminalTab,
      payload: TabTerminalPayload,
      opts: { claim?: boolean } = {},
    ): Promise<void> {
      const { tabId } = tab;
      if (opts.claim && byTabId.has(tabId)) return;
      ensureSubscribed();
      lastSize.set(tabId, { cols: payload.cols, rows: payload.rows });
      const entry: TerminalSession = {
        tabId,
        codeRepoId: tab.codeRepoId,
        cwd: canonicalPath(tab.cwd),
        command: tab.command,
        status: payload.status,
        exitCode: payload.exitCode ?? null,
        error: payload.error ?? null,
        shell: payload.shell,
      };
      byTabId.set(tabId, entry);
      if (payload.snapshot) snapshots.set(tabId, payload.snapshot);
      if (payload.status !== 'running') {
        void attachHeadlessTerminal(tabId, tab.launchKind);
        return;
      }
      adopting.set(tabId, []);
      void attachHeadlessTerminal(tabId, tab.launchKind);
      try {
        const take = opts.claim ? control.terminalClaim : control.terminalAdopt;
        if (!take) throw new Error('terminal move is not supported');
        replayAdopted(tabId, await take(tabId));
      } catch (err) {
        adopting.delete(tabId);
        logError('terminals', `${tabId}: adopt failed`, err);
        failAdopt(entry, !!opts.claim, err);
      }
    }

    /** A refused claim leaves no trace (the terminal belongs to another window) unless a launch
     * registered the id meanwhile; a failed move marks the session failed. */
    function failAdopt(entry: TerminalSession, claim: boolean, err: unknown): void {
      const current = byTabId.get(entry.tabId);
      if (claim) {
        if (toRaw(current) === entry) forget(entry.tabId);
        return;
      }
      if (!current) return;
      current.status = 'failed';
      current.error = errorText(err);
    }

    function terminalSession(tabId: string): TerminalSession | undefined {
      return byTabId.get(tabId);
    }

    /** Count of live (not exited/failed) sessions whose cwd matches `path`, canonicalized as
     * `openTerminalSession`'s is; an exited shell repaints the row though its tab stays. */
    function terminalCountAtPath(path: string): number {
      const target = canonicalPath(path);
      let count = 0;
      for (const sess of byTabId.values()) {
        if (sess.cwd === target && sess.status !== 'exited' && sess.status !== 'failed') count++;
      }
      return count;
    }

    /** Attaches the sink as tabId's output handler, draining anything queued for it; returns the
     * detach function. */
    function onTerminalOutput(tabId: string, sink: (bytes: Uint8Array) => void): () => void {
      ensureSubscribed();
      sinks.set(tabId, sink);

      const snapshot = snapshots.get(tabId);
      if (snapshot !== undefined) {
        snapshots.delete(tabId);
        sink(encoder.encode(snapshot));
      }
      const drained = drainByTabId.get(tabId);
      if (drained) {
        drainByTabId.delete(tabId);
        for (const chunk of drained.chunks) sink(chunk);
      }

      return () => {
        if (sinks.get(tabId) === sink) sinks.delete(tabId);
      };
    }

    return {
      terminalDefaults,
      byTabId,
      hydrateTerminalDefaults,
      openTerminalSession,
      writeTerminal,
      resizeTerminal,
      closeTerminalSession,
      detachTerminalSession,
      prepareTerminalMove,
      releaseTerminalMove,
      adoptTerminalSession,
      terminalSession,
      terminalCountAtPath,
      onTerminalOutput,
    };
  });
}
