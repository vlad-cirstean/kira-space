import { ROW_HEIGHT_PX } from '@workbench/lib/rowHeight';

/**
 * getComputedStyle bridge for tokens JavaScript needs as a number: `--kira-graph-row-h`/
 * `--kira-graph-row-h-compact` reach SlickGrid's `rowHeight` and `rowSvg.ts` geometry as pixels the
 * cascade cannot hand over. Colours stay in CSS classes. Re-reads when `<html>`/`<body>` class or
 * style changes (live font-size settings).
 *
 * `getPropertyValue()` on a custom property substitutes `var()` but does not evaluate `calc()`, so
 * each length token is measured through a hidden probe carrying the real CSS property
 * (`height`/`font-size`), as `dateFormat.ts`'s `measureAbsoluteDateWidth`. `--kira-font-ui` is a
 * plain string read.
 */
const LENGTH_TOKENS = [
  '--kira-graph-row-h',
  '--kira-graph-row-h-compact',
  '--kira-graph-t-md',
] as const;
type LengthToken = (typeof LENGTH_TOKENS)[number];

const STRING_TOKENS = ['--kira-font-ui'] as const;
type StringToken = (typeof STRING_TOKENS)[number];

export type TokenName = LengthToken | StringToken;
export type TokenMap = Readonly<Record<TokenName, string>>;

const ALL_TOKENS: readonly TokenName[] = [...LENGTH_TOKENS, ...STRING_TOKENS];

export type TokenChangeListener = (tokens: TokenMap) => void;

/** CSS property a length token's probe is measured through: `height` for the row tokens (read via
 *  `getBoundingClientRect`, what SlickGrid's `rowHeight` needs), `font-size` for the type-scale
 *  token (`getComputedStyle` resolves its `calc()` without layout). */
const PROBE_PROPERTY: Readonly<Record<LengthToken, 'height' | 'fontSize'>> = {
  '--kira-graph-row-h': 'height',
  '--kira-graph-row-h-compact': 'height',
  '--kira-graph-t-md': 'fontSize',
};

interface LengthProbe {
  readonly el: HTMLElement;
  read(): string;
}

/** Tokens are `:root`-scoped (`theme/git.css`), so a probe resolves anywhere it is mounted;
 *  `document.body` is used so this never depends on `#target` being a connected node (a test double
 *  need not be one). `undefined` outside a browser (bun has no `document`, as
 *  `measureAbsoluteDateWidth` returns `0` there). */
function createProbe(token: LengthToken): LengthProbe | undefined {
  if (typeof document === 'undefined' || !document.body) return undefined;
  const el = document.createElement('div');
  el.className = 'pointer-events-none invisible absolute w-0';
  const property = PROBE_PROPERTY[token];
  if (property === 'height') el.style.height = `var(${token})`;
  else el.style.fontSize = `var(${token})`;
  document.body.appendChild(el);
  return {
    el,
    read: () =>
      property === 'height'
        ? `${el.getBoundingClientRect().height}px`
        : getComputedStyle(el).fontSize,
  };
}

export class TokenReader {
  #target: HTMLElement;
  #cache: TokenMap;
  #observer: MutationObserver | undefined;
  #listeners = new Set<TokenChangeListener>();
  readonly #probes: Partial<Record<LengthToken, LengthProbe>> = {};

  constructor(target: HTMLElement = document.documentElement) {
    this.#target = target;
    for (const token of LENGTH_TOKENS) this.#probes[token] = createProbe(token);
    this.#cache = this.#readAll();
  }

  #readAll(): TokenMap {
    const computed = getComputedStyle(this.#target);
    const result = {} as Record<TokenName, string>;
    for (const name of LENGTH_TOKENS) {
      const probe = this.#probes[name];
      result[name] = probe ? probe.read() : computed.getPropertyValue(name).trim();
    }
    for (const name of STRING_TOKENS) {
      result[name] = computed.getPropertyValue(name).trim();
    }
    return result;
  }

  /** Cached token values as of the last read or theme-change re-read. */
  get tokens(): TokenMap {
    return this.#cache;
  }

  /** Force a synchronous re-read, bypassing the cache. */
  refresh(): TokenMap {
    this.#cache = this.#readAll();
    return this.#cache;
  }

  onChange(listener: TokenChangeListener): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /**
   * Watches for a live token change and notifies listeners only when a tracked token's value
   * moved: `CommitGrid.vue`'s listener does a full `invalidateAllRows()` + `render()`, wasted on the
   * other class/style mutations a theme switch makes. A colour-only switch re-renders nothing in
   * JavaScript (SVGs recolour via the cascade).
   *
   * One `MutationObserver` watches `body` and `#target` (`<html>` by default):
   * `applyAppearance` writes `--kira-font-size`/`--kira-graph-font-size` onto
   * `document.documentElement.style`. Observing one element twice is skipped.
   */
  watch(body: HTMLElement = document.body): void {
    if (this.#observer) return;
    this.#observer = new MutationObserver(() => {
      const previous = this.#cache;
      const next = this.refresh();
      if (ALL_TOKENS.every((name) => previous[name] === next[name])) return;
      for (const listener of this.#listeners) listener(next);
    });
    this.#observer.observe(body, { attributes: true, attributeFilter: ['class', 'style'] });
    if (this.#target !== body) {
      this.#observer.observe(this.#target, {
        attributes: true,
        attributeFilter: ['class', 'style'],
      });
    }
  }

  dispose(): void {
    this.#observer?.disconnect();
    this.#observer = undefined;
    this.#listeners.clear();
    for (const probe of Object.values(this.#probes)) probe?.el.remove();
  }
}

/** Fallbacks outside a real browser (no stylesheet loaded). */
const FALLBACK_GRAPH_ROW_PX = 46;

/**
 * `--kira-graph-row-h` as pixels: the height of a row with a ref/PR badge line. A malformed or
 * missing value falls back rather than putting `NaN` into SlickGrid's `rowHeight`.
 */
export function rowHeightPx(reader: TokenReader): number {
  const parsed = Number.parseFloat(reader.tokens['--kira-graph-row-h']);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : FALLBACK_GRAPH_ROW_PX;
}

/** `--kira-graph-row-h-compact` as a pixel number: an undecorated row, and the grid's default `rowHeight`. */
export function compactRowHeightPx(reader: TokenReader): number {
  const parsed = Number.parseFloat(reader.tokens['--kira-graph-row-h-compact']);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : ROW_HEIGHT_PX.comfortable;
}
