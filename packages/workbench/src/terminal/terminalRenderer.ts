// The sole contact with `@xterm/xterm`, reached only through a dynamic `import()` so it stays out
// of the boot bundle.
import { FitAddon } from '@xterm/addon-fit';
import { SerializeAddon } from '@xterm/addon-serialize';
import { WebLinksAddon } from '@xterm/addon-web-links';
import { Terminal } from '@xterm/xterm';
import '@xterm/xterm/css/xterm.css';
import { tooltipContentVariants } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { useEventListener } from '@vueuse/core';
import { copyOrReportError } from '../behaviour/clipboard';
import { announceApp } from '../behaviour/liveRegion';
import { isPrimaryModifier, primaryModifierName } from '../shortcuts/keys';
import { useContextMenuStore } from '../state/contextMenu';
import { registerTabRuntimeCleanup } from '../state/tabRuntime';
import { createFileLinkProvider } from './fileLinkProvider';
import { type HoveredLink, linkMenuItems } from './linkMenu';

interface Attached {
  term: Terminal;
  fit: FitAddon;
  serialize: SerializeAddon;
  scrollback: number;
  host: HTMLDivElement;
  off: () => void;
  /** Attaches the renderer to `host`; the first call does the work. */
  open: () => void;
}

// A package cannot import the app's settings and terminals stores, so the app's TerminalView passes
// in what this touches.
export interface TerminalRendererDeps {
  /** Read fresh at call time. */
  appearance(): { fontFamily: string; fontSize: number };
  onTerminalOutput(tabId: string, cb: (bytes: Uint8Array) => void): () => void;
  writeTerminal(tabId: string, bytes: Uint8Array): void;
  /** Opens an http(s) link from terminal output; never throws. */
  openLink(url: string): void;
  /** 'modifier': Cmd-click (mac) or Ctrl-click, with a hover hint. 'tap': plain click/tap
   * (phone). */
  linkActivation: 'modifier' | 'tap';
  /** Kira Space desktop only; absent means file paths are not links. */
  fileLinks?: TerminalFileLinks;
}

export interface FileLinkTarget {
  path: string;
  line: number | null;
  col: number | null;
}

export interface TerminalFileLinks {
  /** One answer per path: the absolute path of the openable file it names, else null; tries
   * `tabId`'s live cwd, then its start cwd. */
  resolve(tabId: string, paths: string[]): Promise<(string | null)[]>;
  /** Opens one target in Kira Space; never throws (announces a failure). */
  open(tabId: string, target: FileLinkTarget): void;
}

// Mirrors the Go OpenExternalURL rule; Go stays the authority.
function isWebUrl(uri: string): boolean {
  if (!URL.canParse(uri)) return false;
  const u = new URL(uri);
  return (u.protocol === 'http:' || u.protocol === 'https:') && u.host !== '';
}

interface LinkHint {
  show(event: MouseEvent, uri: string): void;
  hide(): void;
}

function createLinkHint(term: Terminal): LinkHint | null {
  const root = term.element;
  if (!root) return null;
  const el = document.createElement('div');
  // xterm-hover keeps the hint's own mouse events from activating links under it.
  el.className = `xterm-hover absolute ${tooltipContentVariants()}`;
  // Inline style: the tooltip's inline-flex would beat a `hidden` class.
  el.style.display = 'none';
  el.dataset.testid = 'terminal-link-hint';
  root.append(el);
  return {
    show(event, uri) {
      const box = root.getBoundingClientRect();
      el.textContent = [
        uri,
        t('workbench.terminal.link.tooltip', { modifier: primaryModifierName() }),
      ].join('\n');
      el.style.display = '';
      const left = Math.min(event.clientX - box.left, Math.max(0, box.width - el.offsetWidth));
      el.style.left = `${Math.max(0, left)}px`;
      const below = event.clientY - box.top + 16;
      // Links sit near the bottom (above Claude Code's input), so flip above the pointer there.
      const top =
        below + el.offsetHeight > box.height
          ? event.clientY - box.top - el.offsetHeight - 8
          : below;
      el.style.top = `${Math.max(0, top)}px`;
    },
    hide() {
      el.style.display = 'none';
    },
  };
}

// Module-level, not in the component: a tab switch unmounts RepoTerminalView, but the live Terminal
// survives it.
const byTabId = new Map<string, Attached>();

// RAM probe: per-terminal buffer stats; the drain total comes from the terminals store's hook.
if (__KIRA_DEBUG_HOOKS__) {
  const w = window as unknown as Record<string, unknown>;
  w.__kiraTerminalStats = () => ({
    terminals: Array.from(byTabId, ([id, a]) => ({
      id,
      opened: a.term.element !== undefined,
      cols: a.term.cols,
      rows: a.term.rows,
      bufferLines: a.term.buffer.normal.length,
      scrollback: a.term.options.scrollback,
    })),
    drainBytes: (w.__kiraTerminalDrainBytes as (() => number) | undefined)?.() ?? 0,
  });
}

// Tab close never imports this module (it would pull @xterm into the boot bundle); cleanup
// registers via `registerTabRuntimeCleanup` once a terminal opens.
registerTabRuntimeCleanup((tabId) => {
  const attached = byTabId.get(tabId);
  if (!attached) return;
  byTabId.delete(tabId);
  attached.off();
  attached.term.dispose();
});

function cssVar(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

// Only the four colours with a token are themed; the sixteen ANSI colours keep xterm's defaults (VS
// Code Dark+) on purpose.
function terminalTheme(): import('@xterm/xterm').ITheme {
  return {
    background: cssVar('--kira-bg-chrome'),
    foreground: cssVar('--kira-fg'),
    cursor: cssVar('--kira-fg'),
    selectionBackground: cssVar('--kira-select-text'),
    selectionInactiveBackground: cssVar('--kira-select'),
    scrollbarSliderBackground: cssVar('--kira-scrollbar'),
    scrollbarSliderHoverBackground: cssVar('--kira-scrollbar-hover'),
    scrollbarSliderActiveBackground: cssVar('--kira-scrollbar-active'),
  };
}

const encoder = new TextEncoder();

// Claude Code keeps its own transcript, so a TUI user scrolls back a screen or two; each line costs
// cols x 4 bytes.
const AGENT_SCROLLBACK = 1000;
const DEFAULT_SCROLLBACK = 5000;

/** Returns tabId's Terminal, creating it on first call; `host` is a detached `<div>` the view
 * appends, and `term.open` waits for `openTerminalIfNeeded`. */
export function getOrCreateTerminal(
  tabId: string,
  deps: TerminalRendererDeps,
  size?: { cols: number; rows: number },
  launchKind?: string,
): Attached {
  const existing = byTabId.get(tabId);
  if (existing) return existing;

  const host = document.createElement('div');
  host.classList.add('h-full', 'w-full');

  const appearance = deps.appearance();
  let hint: LinkHint | null = null;
  // The link under the pointer, for the right-click menu; xterm has no "link at point" API.
  let hovered: HoveredLink | null = null;
  const activate = (event: MouseEvent, uri: string): void => {
    // xterm activates on mouseup of any button; a right-click opens the menu instead.
    if (event.button !== 0) return;
    if (deps.linkActivation === 'modifier' && !isPrimaryModifier(event)) return;
    if (!isWebUrl(uri)) return;
    hint?.hide();
    deps.openLink(uri);
  };
  const linkHover = {
    hover: (e: MouseEvent, uri: string) => {
      hovered = { kind: 'web', uri };
      hint?.show(e, uri);
    },
    leave: () => {
      hovered = null;
      hint?.hide();
    },
  };
  const scrollback = launchKind === 'agent' ? AGENT_SCROLLBACK : DEFAULT_SCROLLBACK;
  const term = new Terminal({
    ...(size ?? {}),
    linkHandler: { activate, ...linkHover, allowNonHttpProtocols: false },
    scrollback,
    cursorBlink: true,
    allowProposedApi: false,
    // VS Code parity: keeps screens cleared with ED2 in scrollback.
    scrollOnEraseInDisplay: true,
    fontFamily: appearance.fontFamily,
    fontSize: appearance.fontSize,
    theme: terminalTheme(),
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  const serialize = new SerializeAddon();
  term.loadAddon(serialize);
  term.loadAddon(new WebLinksAddon(activate, linkHover));
  // Shift+Enter sends ESC CR, xterm's own Alt+Enter bytes: a newline in Claude Code and zsh.
  term.attachCustomKeyEventHandler((ev) => {
    if (ev.key !== 'Enter' || !ev.shiftKey || ev.metaKey || ev.ctrlKey || ev.altKey) return true;
    if (ev.type === 'keydown' && !ev.isComposing) {
      ev.preventDefault();
      term.input('\x1b\r', true);
    }
    return false;
  });
  const fileLinks = deps.fileLinks;
  if (fileLinks) {
    term.registerLinkProvider(
      createFileLinkProvider(term, tabId, fileLinks, {
        open: (event, target) => {
          if (event.button !== 0) return;
          if (deps.linkActivation === 'modifier' && !isPrimaryModifier(event)) return;
          hint?.hide();
          fileLinks.open(tabId, target);
        },
        hover: (event, text, link) => {
          hovered = link;
          hint?.show(event, text);
        },
        leave: linkHover.leave,
      }),
    );
  }

  const off = deps.onTerminalOutput(tabId, (bytes) => term.write(bytes));
  // `onData` is UTF-8 text; `onBinary` is byte-per-char (mouse, Alt-meta) sent 1:1: swapping them
  // corrupts non-ASCII text or binary escapes.
  term.onData((d) => deps.writeTerminal(tabId, encoder.encode(d)));
  term.onBinary((d) => {
    const bytes = new Uint8Array(d.length);
    for (let i = 0; i < d.length; i++) bytes[i] = d.charCodeAt(i) & 0xff;
    deps.writeTerminal(tabId, bytes);
  });

  const menuActions = {
    openLink: (uri: string) => {
      if (isWebUrl(uri)) deps.openLink(uri);
    },
    openFile: (target: FileLinkTarget) => deps.fileLinks?.open(tabId, target),
    copy: (text: string) => void copyOrReportError(text, announceApp),
  };
  const onContextMenu = (e: MouseEvent): void => {
    if (!hovered) return;
    e.preventDefault();
    e.stopPropagation();
    hint?.hide();
    useContextMenuStore().openContextMenu(e, linkMenuItems(hovered, menuActions));
  };

  const onPaste = (e: ClipboardEvent): void => {
    e.preventDefault();
    e.stopPropagation();
    const text = e.clipboardData?.getData('text/plain') ?? '';
    if (text) term.paste(stripControls(text));
  };

  let opened = false;
  const open = (): void => {
    if (opened) return;
    opened = true;
    term.open(host);
    // Capture runs before xterm's own paste listener on the textarea, which keeps ESC: a pasted
    // bracketed-paste end marker would end the paste early and run the rest.
    useEventListener(term.element, 'paste', onPaste, { capture: true });
    if (deps.linkActivation !== 'modifier') return;
    hint = createLinkHint(term);
    // Capture runs before xterm's own contextmenu listener on the same element (word select).
    useEventListener(term.element, 'contextmenu', onContextMenu, { capture: true });
  };

  const attached: Attached = { term, fit, serialize, scrollback, host, off, open };
  byTabId.set(tabId, attached);
  return attached;
}

/** Attaches tabId's renderer to its host on first call; no-op for an id with no terminal. */
export function openTerminalIfNeeded(tabId: string): void {
  byTabId.get(tabId)?.open();
}

/** Re-measures tabId's terminal against its container and applies it; RepoTerminalView's
 * ResizeObserver feeds the result to `resizeTerminal`. */
export function fitTerminal(tabId: string): { cols: number; rows: number } | null {
  const attached = byTabId.get(tabId);
  if (!attached) return null;
  attached.fit.fit();
  return { cols: attached.term.cols, rows: attached.term.rows };
}

// Bounds the snapshot that crosses the bridge twice on a tab move.
const SNAPSHOT_LIMIT_BYTES = 4 * 1024 * 1024;

/** tabId's screen and scrollback as escape sequences, for a tab move; waits for xterm to parse
 * everything already written. */
export async function serializeTerminal(
  tabId: string,
  maxBytes: number = SNAPSHOT_LIMIT_BYTES,
): Promise<{ snapshot: string; cols: number; rows: number } | null> {
  const attached = byTabId.get(tabId);
  if (!attached) return null;
  const { term, serialize } = attached;
  await new Promise<void>((resolve) => term.write('', resolve));
  let scrollback = attached.scrollback;
  let snapshot = serialize.serialize({ scrollback });
  while (encoder.encode(snapshot).length > maxBytes && scrollback > 0) {
    scrollback = Math.floor(scrollback / 2);
    snapshot = serialize.serialize({ scrollback });
  }
  return { snapshot, cols: term.cols, rows: term.rows };
}

/** Whether the shell in tabId's terminal set bracketed paste, so a paste lands as text to edit. */
export function canPasteIntoTerminal(tabId: string): boolean {
  return byTabId.get(tabId)?.term.modes.bracketedPasteMode === true;
}

// xterm's paste() keeps ESC: an embedded bracketed-paste end marker would end the paste early and
// run the rest.
// biome-ignore lint/suspicious/noControlCharactersInRegex: the control characters are the point
const CONTROLS = /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/g;

function stripControls(text: string): string {
  return text.replace(CONTROLS, '');
}

/** Pastes text at tabId's prompt as bracketed paste: the shell inserts its newlines as text and
 * runs nothing until the user presses Enter. False, nothing sent, when the shell did not ask for
 * bracketed paste: a plain paste would run each line. */
export function pasteIntoTerminal(tabId: string, text: string): boolean {
  const attached = byTabId.get(tabId);
  if (!attached?.term.modes.bracketedPasteMode) return false;
  attached.term.paste(stripControls(text).replace(/\n+$/, ''));
  attached.term.focus();
  return true;
}

/** Gives tabId's terminal the keyboard; false when no terminal is attached for it. */
export function focusTerminal(tabId: string): boolean {
  const attached = byTabId.get(tabId);
  if (!attached) return false;
  attached.term.focus();
  return true;
}

/** The last `lines` non-empty-trailing rows of tabId's terminal, '' when it has none. */
export function tailTerminal(tabId: string, lines: number): string {
  const attached = byTabId.get(tabId);
  if (!attached) return '';
  const buf = attached.term.buffer.active;
  const out: string[] = [];
  for (let y = 0; y < buf.length; y++) out.push(buf.getLine(y)?.translateToString(true) ?? '');
  while (out.length > 0 && out[out.length - 1] === '') out.pop();
  return out.slice(-lines).join('\n');
}

/** Re-applies the live "Data font" setting to an open terminal and re-fits it. */
export function applyTerminalAppearance(
  tabId: string,
  deps: TerminalRendererDeps,
): { cols: number; rows: number } | null {
  const attached = byTabId.get(tabId);
  if (!attached) return null;
  const appearance = deps.appearance();
  attached.term.options.fontFamily = appearance.fontFamily;
  attached.term.options.fontSize = appearance.fontSize;
  return fitTerminal(tabId);
}
