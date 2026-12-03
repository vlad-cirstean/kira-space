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
  /** Read once at the tab's first mount, never watched: the component is keyed by tab.id and
   * a session is never reopened for the same tab. */
  tabState: TerminalMountTabState;
  /** The caller's own template ref, so its `container` binding stays a real script reference
   * (biome cannot see `ref="container"` in templates). */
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

/** The mount/resize/appearance-watch/unmount lifecycle around terminalRenderer.ts. The view keeps
 *  its own template and whatever renders around `container`. */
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

  // A drag-resize or a layout storm produces many sizes; the pty needs only the one it settles on,
  // and none when the grid did not change (a SIGWINCH redraws the whole screen).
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

    // Fit runs once per animation frame; the pty hears only a settled, changed size. Not
    // useResizeObserver: this runs after an await, past Vue's instance tracking.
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

  // A tab switch only stops the observer and detaches the host; the live Terminal and its pty
  // survive. Only a real close tears them down (dropResources).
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

  /** Gives the terminal the keyboard; a call before the renderer is ready applies once it is. */
  function focusTerminal(): void {
    if (renderer) renderer.focusTerminal(tabId);
    else pendingFocus = true;
  }

  return { session, footerText, focusTerminal };
}
