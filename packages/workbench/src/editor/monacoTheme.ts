// The app's monaco.ts re-exports `KIRA_EDITOR_THEME` from here.
export type MonacoModule = typeof import('./monacoEntry');

// Read once from getComputedStyle against tokens.css. The app has one fixed dark design with no
// toggle (tokens.css names each value after the VS Code theme key it fills, e.g. "--kira-bg" for
// editor.background), so `base: 'vs-dark'` and one theme suffice.
export const KIRA_EDITOR_THEME = 'kira-editor';

// WebKit (the packaged WKWebView engine, `webkit` in playwright.config.ts) canonicalises a custom
// property's colour to its shortest serialization: `#ccc` for `#cccccc`, a bare keyword when one
// matches (`#808080` becomes `"gray"`). Monaco's `defineTheme` accepts only hex for a token rule's
// `foreground` and throws ("Illegal value for token color: #ccc"), permanently rejecting
// `loadMonaco()`'s memoised promise: every MonacoHost stays on its pending `<pre>` with one console
// error. Chromium does not canonicalise, so both forms went unnoticed until a WebKit run.
//
// A canvas 2D `fillStyle` setter accepts the full CSS `<color>` grammar. Reading the string back
// serializes only as far as the engine goes: Chromium and WebKit return a `color()` string for a
// `color-mix()` token (`--kira-search-match`), which an rgba-only regex missed, so the raw string
// reached `Color.fromHex` and silently became `Color.red`. Reading the rendered pixel via
// `getImageData` is engine-agnostic: whatever the colour computes to, it returns RGBA bytes.
let normalizeCanvasCtx: CanvasRenderingContext2D | null | undefined;

// Alpha: a translucent token (`color-mix(... transparent)`, e.g. `--kira-search-match`) needs its
// alpha byte carried through `editor.defineTheme`'s `colors`, which go through `Color.fromHex`
// (`StandaloneTheme.getColors()`, accepting `#RGB`/`#RGBA`/`#RRGGBB`/`#RRGGBBAA`). Always emitting
// `#rrggbbaa` maps a translucent token without painting a widget red, and `ColorMap.getId`
// (`tokenization.js`) accepts it for token `rules` foregrounds too, so one format serves both.
function normalizeColor(color: string): string {
  if (normalizeCanvasCtx === undefined) {
    const canvas = document.createElement('canvas');
    canvas.width = 1;
    canvas.height = 1;
    normalizeCanvasCtx = canvas.getContext('2d');
    // 'copy' replaces the destination pixel instead of compositing over the previous draw, so a
    // translucent `color` reads back as itself.
    if (normalizeCanvasCtx) normalizeCanvasCtx.globalCompositeOperation = 'copy';
  }
  if (!normalizeCanvasCtx) return color; // no canvas 2D support — pass through rather than throw
  normalizeCanvasCtx.fillStyle = '#000000'; // known-good reset, so an invalid `color` leaves this
  normalizeCanvasCtx.fillStyle = color;
  normalizeCanvasCtx.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = normalizeCanvasCtx.getImageData(0, 0, 1, 1).data;
  const byte = (n: number): string => n.toString(16).padStart(2, '0');
  return `#${byte(r)}${byte(g)}${byte(b)}${byte(a)}`;
}

export function cssVar(name: string, fallback: string): string {
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return normalizeColor(value || fallback);
}

// Editor chrome colours and token colours as one Monaco `defineTheme` call. The `.cm-kira-*`
// classes live as scoped CSS on `MonacoHost.vue`, renamed `.kira-ed-*`.

// Token-colour table: Lezer tag group -> Monarch scope, keyed by the `--kira-syntax-*` custom
// property `theme.ts`'s `kiraHighlightStyle` reads.
function tokenRules(): { token: string; foreground?: string; fontStyle?: string }[] {
  const comment = cssVar('--kira-syntax-comment', '#7f9a6f');
  const string = cssVar('--kira-syntax-string', '#d29a7e');
  const number = cssVar('--kira-syntax-number', '#b4c79e');
  const keyword = cssVar('--kira-syntax-keyword', '#6e9fd8');
  const control = cssVar('--kira-syntax-control', '#c296c4');
  const property = cssVar('--kira-syntax-property', '#93c6e8');
  const name = cssVar('--kira-syntax-name', '#93c6e8');
  const fn = cssVar('--kira-syntax-function', '#d8d2a0');
  const tag = cssVar('--kira-syntax-tag', '#6e9fd8');
  const attribute = cssVar('--kira-syntax-attribute', '#93c6e8');
  const operator = cssVar('--kira-syntax-operator', '#d4d4d8');
  const punctuation = cssVar('--kira-syntax-punctuation', '#d4d4d8');
  const meta = cssVar('--kira-syntax-meta', '#8e8e97');
  const invalid = cssVar('--kira-syntax-invalid', '#e66e68');

  // `foreground` strips a leading '#' — Monaco's `editor.IStandaloneThemeData['rules']` wants the
  // bare hex, unlike `colors` below which wants the full `#RRGGBB` string.
  const bare = (hex: string): string => hex.replace(/^#/, '');

  return [
    { token: 'comment', foreground: bare(comment) },
    { token: 'string', foreground: bare(string) },
    { token: 'string.sql', foreground: bare(string) },
    { token: 'string.escape', foreground: bare(string) },
    { token: 'number', foreground: bare(number) },
    { token: 'keyword', foreground: bare(keyword) },
    // No separate `type.identifier` row (TS/JS emit it for `[A-Z]...` identifiers):
    // `ThemeTrieElement.match` (tokenization.js) falls back to the nearest registered ancestor, so
    // it resolves to the `type` rule.
    { token: 'type', foreground: bare(keyword) },
    { token: 'constant', foreground: bare(keyword) },
    { token: 'keyword.control', foreground: bare(control) },
    { token: 'variable.name', foreground: bare(property) },
    // Not dead: `ini.js`, `less.js`, `lua.js`, `julia.js`, `scala.js`, `abap.js` and `clojure.js`
    // emit a bare `key` token.
    { token: 'key', foreground: bare(property) },
    // Monaco's YAML grammar emits mapping keys as `type.yaml`, which the `type` rule above would
    // paint keyword blue, the same as `true`/`null`.
    { token: 'type.yaml', foreground: bare(property) },
    { token: 'operators.yaml', foreground: bare(operator) },
    { token: 'strong', fontStyle: 'bold' },
    { token: 'emphasis', fontStyle: 'italic' },
    // Monaco's JSON tokenizer (`languages/features/json/tokenization.js`) emits `string.key.json`
    // for keys and `string.value.json` for values, so they get distinct colours. `string.value` is
    // explicit so it never picks up `string.key`'s colour if the trie shape changes upstream.
    { token: 'string.key', foreground: bare(property) },
    { token: 'string.value', foreground: bare(string) },
    // The decorator/annotation token `withDecorators` (monarch/decorators.ts) prepends for
    // TypeScript/JavaScript; Java's grammar emits it for `@Override`.
    { token: 'annotation', foreground: bare(fn) },
    { token: 'attribute.name', foreground: bare(attribute) },
    { token: 'identifier', foreground: bare(name) },
    { token: 'variable', foreground: bare(name) },
    { token: 'entity.name.function', foreground: bare(fn) },
    { token: 'predefined', foreground: bare(fn) },
    { token: 'tag', foreground: bare(tag) },
    { token: 'operator', foreground: bare(operator) },
    { token: 'delimiter', foreground: bare(punctuation) },
    { token: 'delimiter.parenthesis', foreground: bare(punctuation) },
    { token: 'delimiter.bracket', foreground: bare(punctuation) },
    { token: 'metatag', foreground: bare(meta) },
    { token: 'invalid', foreground: bare(invalid) },
  ];
}

/** Defines `KIRA_EDITOR_THEME`, applied by every editor surface (repo view/diff, every
 *  `MonacoHost.vue`). Idempotent: `defineTheme` under the same name redefines it. */
export function defineKiraTheme(mod: MonacoModule): void {
  mod.editor.defineTheme(KIRA_EDITOR_THEME, {
    base: 'vs-dark',
    inherit: true,
    rules: tokenRules(),
    colors: {
      'editor.background': cssVar('--kira-bg', '#1b1b1e'),
      'editor.foreground': cssVar('--kira-fg', '#d4d4d8'),
      'editorWidget.background': cssVar('--kira-bg-elevated', '#212125'),
      'editorWidget.border': cssVar('--kira-border', '#323237'),
      'editor.selectionBackground': cssVar('--kira-select-text', '#45454d'),
      'editor.lineHighlightBackground': cssVar('--kira-bg-input', '#27272c'),
      'editorLineNumber.foreground': cssVar('--kira-fg-muted', '#a1a1aa'),
      'editorCursor.foreground': cssVar('--kira-fg', '#d4d4d8'),
      'editorGutter.background': cssVar('--kira-bg', '#1b1b1e'),
      focusBorder: cssVar('--kira-focus', '#a1a1aa'),
      // Sashes (diff split, widget resize) default to focusBorder; keep them grey.
      'sash.hoverBorder': cssVar('--kira-resize-hover', '#52525b'),
      // The themed wavy underline replacing CodeMirror's hard-coded raster squiggle.
      'editorError.foreground': cssVar('--kira-error', '#e66e68'),
      'editorWarning.foreground': cssVar('--kira-warn', '#d5b449'),
      // `.cm-tooltip-lint`'s chrome, reused for Monaco's own hover widget.
      'editorHoverWidget.background': cssVar('--kira-bg-elevated', '#212125'),
      'editorHoverWidget.border': cssVar('--kira-border', '#323237'),
      // The completion popup's chrome — primitives.css's own floating-panel tokens.
      'editorSuggestWidget.background': cssVar('--kira-bg-elevated', '#212125'),
      'editorSuggestWidget.border': cssVar('--kira-border', '#323237'),
      'editorSuggestWidget.selectedBackground': cssVar('--kira-select', '#36363c'),
      'editorSuggestWidget.highlightForeground': cssVar('--kira-syntax-function', '#d8d2a0'),

      // The keys above cover the editor surface. The context menu, rest of the suggest widget,
      // find/peek widgets and reparented lists read a ~40-key set that `base: 'vs-dark'` answers
      // with hardcoded literals (the menu's `#3C3C3C` vs `--kira-bg-elevated` `#212125`). Each key
      // below was read from the Monaco stylesheet or default-style object consuming it
      // (`menu.js` `getMenuWidgetCSS`, `suggest.css`, `listColors.js`) and mapped to an existing
      // `--kira-*` token.
      'menu.background': cssVar('--kira-bg-elevated', '#212125'),
      'menu.foreground': cssVar('--kira-fg', '#d4d4d8'),
      'menu.selectionBackground': cssVar('--kira-bg-input', '#27272c'),
      'menu.selectionForeground': cssVar('--kira-fg', '#d4d4d8'),
      'menu.separatorBackground': cssVar('--kira-border', '#323237'),
      'menu.border': cssVar('--kira-border', '#323237'),

      'editorSuggestWidget.foreground': cssVar('--kira-fg', '#d4d4d8'),
      'editorSuggestWidget.selectedForeground': cssVar('--kira-fg', '#d4d4d8'),
      'editorSuggestWidget.focusHighlightForeground': cssVar('--kira-syntax-function', '#d8d2a0'),
      'editorSuggestWidget.selectedIconForeground': cssVar('--kira-fg-muted', '#a1a1aa'),
      'editorSuggestWidgetStatus.foreground': cssVar('--kira-fg-muted', '#a1a1aa'),

      'list.hoverBackground': cssVar('--kira-bg-input', '#27272c'),
      'list.hoverForeground': cssVar('--kira-fg', '#d4d4d8'),
      'list.activeSelectionBackground': cssVar('--kira-select', '#36363c'),
      'list.activeSelectionForeground': cssVar('--kira-fg', '#d4d4d8'),
      'list.focusBackground': cssVar('--kira-select', '#36363c'),
      'list.focusOutline': cssVar('--kira-focus', '#a1a1aa'),
      // vs-dark ships blue for each of these; keep selection, highlight and drop grey.
      'editor.inactiveSelectionBackground': cssVar('--kira-select', '#36363c'),
      'editor.selectionHighlightBackground': cssVar('--kira-select', '#36363c'),
      'editor.wordHighlightStrongBackground': cssVar('--kira-select', '#36363c'),
      'editor.hoverHighlightBackground': cssVar('--kira-select', '#36363c'),
      'list.inactiveSelectionBackground': cssVar('--kira-select', '#36363c'),
      'list.inactiveFocusBackground': cssVar('--kira-select', '#36363c'),
      'list.dropBackground': cssVar('--kira-select', '#36363c'),
      'peekViewResult.selectionBackground': cssVar('--kira-select', '#36363c'),
      'inputOption.activeBackground': cssVar('--kira-select', '#36363c'),
      'inputOption.activeForeground': cssVar('--kira-fg', '#d4d4d8'),
      'inputOption.activeBorder': cssVar('--kira-select-edge', '#71717a'),
      'peekView.border': cssVar('--kira-select-edge', '#71717a'),
      'minimap.selectionHighlight': cssVar('--kira-select-text', '#45454d'),
      'list.highlightForeground': cssVar('--kira-syntax-function', '#d8d2a0'),

      'dropdown.background': cssVar('--kira-bg-input', '#27272c'),
      'dropdown.foreground': cssVar('--kira-fg', '#d4d4d8'),
      'dropdown.border': cssVar('--kira-border', '#323237'),

      'input.background': cssVar('--kira-bg-input', '#27272c'),
      'input.foreground': cssVar('--kira-fg', '#d4d4d8'),
      'input.border': cssVar('--kira-border', '#323237'),

      'editorWidget.foreground': cssVar('--kira-fg', '#d4d4d8'),
      'widget.border': cssVar('--kira-border', '#323237'),
      // `--kira-shadow` is a `box-shadow` shorthand, not a `<color>`, so it cannot feed
      // `Color.fromHex`; `--kira-border` stands in.
      'widget.shadow': cssVar('--kira-border', '#323237'),

      'scrollbarSlider.background': cssVar('--kira-scrollbar', '#323237'),
      'scrollbarSlider.hoverBackground': cssVar('--kira-scrollbar-hover', '#8e8e97'),
      'scrollbarSlider.activeBackground': cssVar('--kira-scrollbar-active', '#8e8e97'),

      'peekViewEditor.background': cssVar('--kira-bg', '#1b1b1e'),
      'peekViewResult.background': cssVar('--kira-bg-elevated', '#212125'),
      'peekViewTitle.background': cssVar('--kira-bg-chrome', '#131315'),

      // `--kira-search-match` is translucent (alpha branch as the scrollbar above);
      // `--kira-search-match-current` is opaque `--kira-warn`, routed through `cssVar` for consistency.
      'editor.findMatchBackground': cssVar('--kira-search-match-current', '#d5b449'),
      'editor.findMatchHighlightBackground': cssVar('--kira-search-match', '#d5b44940'),

      'textLink.foreground': cssVar('--kira-info', '#69a1e8'),
      'textLink.activeForeground': cssVar('--kira-info', '#69a1e8'),
    },
  });
  // `colorize()` (AutocompleteField's overlay) paints with the global theme, which stays the
  // default light `vs` until an editor mounts with `theme:` set (dark-on-dark text otherwise).
  // Make Kira's theme global from definition.
  mod.editor.setTheme(KIRA_EDITOR_THEME);
}
