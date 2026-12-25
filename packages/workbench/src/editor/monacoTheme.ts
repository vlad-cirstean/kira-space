// The app's monaco.ts re-exports `KIRA_EDITOR_THEME` from here.
export type MonacoModule = typeof import('./monacoEntry');

// Read once from getComputedStyle against tokens.css; the app has one fixed dark design, so `base:
// 'vs-dark'` and one theme suffice.
export const KIRA_EDITOR_THEME = 'kira-editor';

// WebKit canonicalises a custom property's colour to shortest form (`#ccc`, `"gray"`), but Monaco's
// `defineTheme` takes only hex and throws, rejecting `loadMonaco()`'s memoised promise.
let normalizeCanvasCtx: CanvasRenderingContext2D | null | undefined;

// A translucent token (`color-mix(... transparent)`) needs its alpha byte through `defineTheme`'s
// `colors`; always emitting `#rrggbbaa` serves `colors` and token `rules` alike.
function normalizeColor(color: string): string {
  if (normalizeCanvasCtx === undefined) {
    const canvas = document.createElement('canvas');
    canvas.width = 1;
    canvas.height = 1;
    normalizeCanvasCtx = canvas.getContext('2d');
    // 'copy' replaces the destination pixel instead of compositing, so a translucent `color` reads
    // back as itself.
    if (normalizeCanvasCtx) normalizeCanvasCtx.globalCompositeOperation = 'copy';
  }
  if (!normalizeCanvasCtx) return color; // no canvas 2D support — pass through rather than throw
  normalizeCanvasCtx.fillStyle = '#000000'; // known-good reset, so an invalid `color` leaves this
  normalizeCanvasCtx.fillStyle = color;
  const byte = (n: number): string => n.toString(16).padStart(2, '0');
  // A painted pixel is premultiplied and reads back a step off; the serialised colour is exact.
  const exact = /^rgba\((\d+), (\d+), (\d+), ([\d.]+)\)$/.exec(
    String(normalizeCanvasCtx.fillStyle),
  );
  if (exact) {
    const [, red, green, blue, alpha] = exact.map(Number);
    return `#${byte(red)}${byte(green)}${byte(blue)}${byte(Math.round(alpha * 255))}`;
  }
  normalizeCanvasCtx.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = normalizeCanvasCtx.getImageData(0, 0, 1, 1).data;
  return `#${byte(r)}${byte(g)}${byte(b)}${byte(a)}`;
}

function cssVar(name: string, fallback: string): string {
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return normalizeColor(value || fallback);
}

// Editor chrome and token colours as one Monaco `defineTheme` call; the `.cm-kira-*` classes live
// as scoped CSS on `MonacoHost.vue`, renamed `.kira-ed-*`.

// Token-colour table: Lezer tag group to Monarch scope, keyed by the `--kira-syntax-*` property
// `kiraHighlightStyle` reads.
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

  // `foreground` strips a leading '#': Monaco's `rules` want bare hex, unlike `colors` below.
  const bare = (hex: string): string => hex.replace(/^#/, '');

  return [
    { token: 'comment', foreground: bare(comment) },
    { token: 'string', foreground: bare(string) },
    { token: 'string.sql', foreground: bare(string) },
    { token: 'string.escape', foreground: bare(string) },
    { token: 'number', foreground: bare(number) },
    { token: 'keyword', foreground: bare(keyword) },
    // No separate `type.identifier` row: `ThemeTrieElement.match` falls back to the nearest
    // registered ancestor, the `type` rule.
    { token: 'type', foreground: bare(keyword) },
    { token: 'constant', foreground: bare(keyword) },
    { token: 'keyword.control', foreground: bare(control) },
    { token: 'variable.name', foreground: bare(property) },
    // Not dead: `ini.js`, `less.js`, `lua.js`, `julia.js`, `scala.js`, `abap.js` and `clojure.js`
    // emit a bare `key` token.
    { token: 'key', foreground: bare(property) },
    // Monaco's YAML grammar emits mapping keys as `type.yaml`, which the `type` rule would paint
    // keyword blue like `true`/`null`.
    { token: 'type.yaml', foreground: bare(property) },
    { token: 'operators.yaml', foreground: bare(operator) },
    { token: 'strong', fontStyle: 'bold' },
    { token: 'emphasis', fontStyle: 'italic' },
    // Monaco's JSON tokenizer emits `string.key.json` and `string.value.json`; `string.value` is
    // explicit so it never picks up `string.key`'s colour.
    { token: 'string.key', foreground: bare(property) },
    { token: 'string.value', foreground: bare(string) },
    // Decorator token `withDecorators` prepends for TypeScript/JavaScript; Java's grammar emits it
    // for `@Override`.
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

/** Defines `KIRA_EDITOR_THEME` for every editor surface; idempotent, since `defineTheme` under
 * the same name redefines it. */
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
      'diffEditor.removedLineBackground': cssVar('--kira-diff-removed-line', '#ff000033'),
      'diffEditor.insertedLineBackground': cssVar('--kira-diff-added-line', '#9bb95533'),
      'diffEditor.removedTextBackground': cssVar('--kira-diff-removed-text', '#ff000033'),
      'diffEditor.insertedTextBackground': cssVar('--kira-diff-added-text', '#9ccc2c33'),
      'diffEditor.diagonalFill': cssVar('--kira-diff-filler', '#cccccc33'),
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

      // These keys cover the editor surface; menus, suggest, find/peek widgets read ~40 more keys
      // that `base: 'vs-dark'` answers with literals.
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
      // vs-dark ships blue for these; keep selection, highlight and drop grey.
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

      // `--kira-search-match` is translucent (alpha branch as above); `--kira-search-match-current`
      // is opaque `--kira-warn`, routed through `cssVar`.
      'editor.findMatchBackground': cssVar('--kira-search-match-current', '#d5b449'),
      'editor.findMatchHighlightBackground': cssVar('--kira-search-match', '#d5b44940'),

      'textLink.foreground': cssVar('--kira-info', '#69a1e8'),
      'textLink.activeForeground': cssVar('--kira-info', '#69a1e8'),
    },
  });
  // `colorize()` (AutocompleteField's overlay) paints with the global theme, which stays light `vs`
  // until an editor mounts: make Kira's theme global from definition.
  mod.editor.setTheme(KIRA_EDITOR_THEME);
}
