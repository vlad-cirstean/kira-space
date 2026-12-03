import type { TerminalLaunchKind, TerminalTabState } from '@shared/domain/tabs';
import { t } from '@theme/i18n';
import { useDebounceFn } from '@vueuse/core';
import { computed, onMounted, onUnmounted, type Ref, watch } from 'vue';
import type { TerminalRendererDeps } from './terminalRenderer';
import { loadTerminalRenderer } from './terminalRendererLoader';

export type TerminalMountTabState = Pick<
  TerminalTabState,
  'codeRepoId' | 'cwd' | 'command' | 'launchKind'
> & { scriptId?: string; launchToken?: string };

/** The slice of TerminalSession this needs (status/exitCode/error drive footerText). */
export interface TerminalMountSession {
  status: 'starting' | 'running' | 'exited' | 'failed';
  exitCode: number | null;
  error: string | null;
}

export interface UseTerminalMountOptions {
  tabId: string;
  /** Read once at first mount, never watched: the component is keyed by tab.id. */
  tabState: TerminalMountTabState;
  /** The caller's template ref, so biome sees `container` used (it cannot see `ref="container"`).
   */
  container: Ref<HTMLElement | null>;
  rendererDeps: TerminalRendererDeps;
  terminalSession: (tabId: string) => TerminalMountSession | undefined;
  openTerminalSession: (
    tabId: string,
    codeRepoId: string,
    cwd: string,
    cols: number,
    rows: number,
    command: string,
    launchKind: TerminalLaunchKind,
    scriptId: string,
    launchToken: string,
  ) => Promise<void>;
  resizeTerminal: (tabId: string, cols: number, rows: number) => void;
}

/** Mount, resize, appearance-watch and unmount lifecycle around terminalRenderer.ts. */
export function useTerminalMount(options: UseTerminalMountOptions) {
  const {
    tabId,
    tabState,
    container,
    rendererDeps,
    terminalSession,
    openTerminalSession,
    resizeTerminal,
  } = options;

  let resizeObserver: ResizeObserver | null = null;
  let renderer: typeof import('./terminalRenderer') | null = null;
  let pendingFocus = false;
  let frame = 0;
  let lastSent: { cols: number; rows: number } | null = null;
  let pendingSize: { cols: number; rows: number } | null = null;

  // The pty needs only the settled size, and none if the grid did not change (SIGWINCH redraws).
  const flushResize = useDebounceFn(() => {
    const size = pendingSize;
    pendingSize = null;
    if (!size || (lastSent && lastSent.cols === size.cols && lastSent.rows === size.rows)) return;
    lastSent = size;
    resizeTerminal(tabId, size.cols, size.rows);
  }, 100);
  function reportSize(size: { cols: number; rows: number }): void {
    if (lastSent && lastSent.cols === size.cols && lastSent.rows === size.rows) {
      pendingSize = null;
      return;
    }
    pendingSize = size;
    void flushResize();
  }

  const session = computed(() => terminalSession(tabId));
  const footerText = computed(() => {
    const s = session.value;
    if (!s) return '';
    if (s.status === 'failed') return s.error || t('workbench.terminal.startFailed.error');
    if (s.status === 'exited')
      return t('workbench.terminal.exited.status', { code: s.exitCode ?? 0 });
    return '';
  });

  async function mount(): Promise<void> {
    const mod = await loadTerminalRenderer();
    // Unmounted (tab closed/switched away) while the import above was in flight.
    if (!container.value) return;
    renderer = mod;

    const { host } = mod.getOrCreateTerminal(tabId, rendererDeps, undefined, tabState.launchKind);
    container.value.appendChild(host);
    mod.openTerminalIfNeeded(tabId);

    // Only the tab's first mount opens a session; a remount reattaches the live one.
    const isFirstOpen = !terminalSession(tabId);
    const dims = mod.fitTerminal(tabId) ?? { cols: 80, rows: 24 };
    if (pendingFocus) {
      pendingFocus = false;
      mod.focusTerminal(tabId);
    }
    if (isFirstOpen) {
      lastSent = { cols: dims.cols, rows: dims.rows };
      void openTerminalSession(
        tabId,
        tabState.codeRepoId,
        tabState.cwd,
        dims.cols,
        dims.rows,
        tabState.command,
        tabState.launchKind,
        tabState.scriptId ?? '',
        tabState.launchToken ?? '',
      );
    }

    // Fit once per frame; the pty hears only a settled, changed size. No useResizeObserver: runs
    // after an await.
    resizeObserver = new ResizeObserver(() => {
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        const d = mod.fitTerminal(tabId);
        if (d) reportSize(d);
      });
    });
    resizeObserver.observe(container.value);
  }

  onMounted(() => void mount());

  // A tab switch only detaches the host; the Terminal and pty survive until close (dropResources).
  onUnmounted(() => {
    resizeObserver?.disconnect();
    resizeObserver = null;
    if (frame) cancelAnimationFrame(frame);
    frame = 0;
  });

  // The "Data font" setting is read live: a change while open re-applies immediately.
  watch(
    () => {
      const a = rendererDeps.appearance();
      return [a.fontFamily, a.fontSize] as const;
    },
    () => {
      const d = renderer?.applyTerminalAppearance(tabId, rendererDeps);
      if (d) reportSize(d);
    },
  );

  /** Focuses the terminal; before the renderer is ready, applies once it is. */
  function focusTerminal(): void {
    if (renderer) renderer.focusTerminal(tabId);
    else pendingFocus = true;
  }

  return { session, footerText, focusTerminal };
}
