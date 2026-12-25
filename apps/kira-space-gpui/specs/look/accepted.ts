// Differences kept on purpose, one section per area. A row names what it covers and why, down to
// the GPUI value or a bound, so it hides nothing that goes wrong later; one that matches nothing
// any more fails the run.

interface Row {
  state?: RegExp;
  /** The web value. */
  web?: RegExp;
  /** The GPUI value. */
  gpui?: RegExp;
  /** The most two numbers may differ. */
  within?: number;
  prop: RegExp;
  reason: string;
}

/** A row names the node or the text it speaks of. */
export type Accepted = Row &
  ({ testid: RegExp; text?: RegExp } | { testid?: RegExp; text: RegExp });

export const ACCEPTED: Accepted[] = [
  // Data.
  {
    testid: /^editor-(margin|margin-area|native-input|background)$/,
    web: /^yes$/,
    gpui: /^no$/,
    prop: /^present$/,
    reason: "layers of Monaco's own DOM; the GPUI editor draws them inside one element",
  },
  {
    testid: /^editor-line-numbers$/,
    web: /^(yes|no)$/,
    gpui: /^(yes|no)$/,
    prop: /^present$/,
    reason:
      'Monaco hangs the numbers in its margin layer and GPUI in the line box, so the two trees never pair them',
  },
  {
    testid:
      /^(grid-header-(cell|select|sort|key)|grid-column-name|grid-resize-handle|grid-select-all)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: "the web's header cells are SlickGrid's own elements and carry no test id",
  },
  {
    testid: /^definition-data$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'the web sets the data face by class; GPUI names the cell for its font spec',
  },
  {
    testid: /^virtual-list$/,
    web: /^yes$/,
    gpui: /^no$/,
    prop: /^present$/,
    reason: "the web names its virtualizer's scroll box; GPUI's list is the pane's own mark",
  },
  // Git.
  {
    state: /^(git-module|ade-review-uncommitted)/,
    testid:
      /^(connection-state|live-announcements|git-toolbar|refresh-button|badge(-current)?|file-tree-list|repo-graph-split(-(pane|handle)-\d)?)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason:
      'the toolbar, tree, split panes and badges the web specs reach by role or class; both draw them',
  },
  {
    testid: /^grid-canvas$/,
    web: /^yes$/,
    gpui: /^no$/,
    prop: /^present$/,
    reason: "SlickGrid's own canvas element; GPUI's list draws the rows itself",
  },
  {
    testid: /^menu-item-open-shortcut$/,
    within: 17,
    prop: /^(x|w|text left)$/,
    reason:
      'web runs as macOS and draws the ⏎ glyph; GPUI prints the word Enter, right-aligned alike',
  },
  {
    testid: /^menu-item-remove-shortcut$/,
    within: 25,
    prop: /^(x|w|text left|text right)$/,
    reason: 'web runs as macOS and draws ⌘⌫; GPUI prints the Linux chord, Delete',
  },
  {
    state: /^(git-module--git-refs-popover|ade-review-uncommitted)/,
    testid:
      /^(repo-review-host|branch-filter-group|branch-rows|branch-section|branch-tab-(branches|tags|stashes|worktrees))$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'the ref list and its tabs, which the web specs reach by role; both draw them',
  },
  {
    testid: /^tab-activate$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'the press area of a tab; the web tab is that area itself',
  },
  // Agents.
  // API and variables.
  {
    state: /^(variables|colour-band--api-variables)/,
    testid: /^(badge|input-group-addon)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'the source badges and the search glyph the web specs reach by class; both draw them',
  },
  // Operations and special windows.
  {
    state: /^(automations|docker-restore)/,
    testid:
      /^(run-dialog-title|run-param-label|run-start-shortcut|var-chip|card|dialog-body|restore-badge|restore-dialog-title|automations-panel-title|script-row-name|disclosure-trigger|inline-state)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason:
      'titles, labels, cards and chips of the automation and restore dialogs, unnamed on the web; both draw them',
  },
  {
    state: /^docker-module/,
    testid:
      /^(card|status-dot|input-group-addon|key-value-(list|row)|docker-(panel-title|sections?|group-toggle|tab|detail-copy-id|env-copy|logs-filter-group))$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason:
      'Docker titles, tabs, copy buttons and detail rows the web specs reach by role; both draw them',
  },
  {
    state: /^proof-window/,
    testid:
      /^(markdown-(table|row|column-header|cell)|console-result-header-cell|document-head|proof-step-tabs)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'the web draws these as plain table, header and tab elements without a test id',
  },
  {
    testid: /^run-start$/,
    web: /^(yes|no)$/,
    gpui: /^(yes|no)$/,
    text: /^(⌘⏎|Ctrl\+Enter)$/,
    prop: /^text$/,
    reason: 'web runs as macOS and draws ⌘⏎; GPUI prints the chord of the Linux host',
  },
  {
    testid: /^run-start$/,
    within: 34,
    prop: /^(x|w)$/,
    reason: 'as much wider as the words Ctrl+Enter are than ⌘⏎; its right edge stays',
  },
  {
    state: /^proof-window/,
    testid: /^proof-(markdown|diagram)$/,
    gpui: /^#1b1b1e$/,
    prop: /^text colour$/,
    reason:
      'the text view and the diagram picture record no text, so GPUI states unseen copies where they are painted',
  },
  {
    state: /^proof-window/,
    testid: /^diagram-slice$/,
    gpui: /^1$/,
    prop: /^[wh]$/,
    reason: "a slice's mark is one point at the centre it turns about, on the drawn picture",
  },
  {
    state: /^proof-window/,
    testid: /^diagram-slice$/,
    prop: /^([xy]|opacity|background|radius)$/,
    reason: "a slice's mark is one point at the centre it turns about, on the drawn picture",
  },
  {
    state: /^proof-window/,
    testid: /^(diagram-bar|proof-diagram)$/,
    within: 4.5,
    prop: /^([xyh]|text (left|right|centre y))$/,
    reason:
      "merman lays the chart out with its own text measures, so its axes and bars sit up to 4.5px from Mermaid's",
  },
  {
    state: /^proof-window/,
    testid: /^proof-diagram$/,
    text: /^errors$/,
    prop: /^text visible [xywh]$/,
    reason:
      'the turned axis title is one string on the picture; GPUI states it upright at its middle',
  },
  {
    state: /^docker-module--docker-container$/,
    testid: /^docker-row-(name|image)$/,
    within: 190,
    prop: /^w$/,
    reason:
      "the web's span is as wide as its words and GPUI's as its column; the words are compared by themselves",
  },
  {
    state: /^(operations|colour-band--operations)/,
    testid:
      /^(input-group-addon|op-(command|kind)-cell|op-detail-copy-(command|error)|ops-(clear|filter-group|head-cell|list|tab))$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'operation cells, heads and tools the web specs reach by role or tag; both draw them',
  },
  {
    state: /^colour-band--automations-script-rows$/,
    testid: /^script-row-name$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: "the script's name is a plain span of its row on the web",
  },
  {
    state: /^proof-window/,
    testid: /^editor(-lines)?$/,
    web: /^(yes|no)$/,
    gpui: /^(yes|no)$/,
    prop: /^text$/,
    reason:
      "Monaco's hidden input holds the whole text, and its line numbers stand outside the lines",
  },
  {
    state: /^proof-window/,
    testid: /^editor-lines?$/,
    within: 46,
    prop: /^(x|visible x)$/,
    reason: "GPUI's line boxes hold the 46px gutter, which Monaco keeps in a layer beside them",
  },
  {
    state: /^proof-window/,
    testid: /^editor-lines$/,
    within: 46,
    prop: /^(w|visible w)$/,
    reason: "GPUI's line boxes hold the 46px gutter, which Monaco keeps in a layer beside them",
  },
  {
    state: /^proof-window/,
    testid: /^editor-line$/,
    prop: /^(w|visible w)$/,
    reason: 'a Monaco line box spans the editor and a GPUI one its words; neither paints',
  },
  {
    state: /^proof-window/,
    testid: /^editor-line$/,
    web: /^\S+$/,
    prop: /^text string$/,
    reason: 'Monaco writes the spaces of a line as separate no-break ones, which the walk drops',
  },
  {
    state: /^proof-window--proof-table-step$/,
    testid: /^console-result-row$/,
    web: /^\d+$/,
    within: 600,
    prop: /^(y|visible y)$/,
    reason:
      'the grid is scrolled 600px: the web places a row in its whole canvas, GPUI in what shows of it',
  },
  {
    state: /^proof-window--proof-table-step$/,
    testid: /^grid-canvas$/,
    prop: /^(y|h|visible y)$/,
    reason:
      'the grid is scrolled 600px: the web canvas is as high as all rows, GPUI draws those in view',
  },
  {
    state: /^(proof-window|colour-band--proof-window)/,
    testid: /^proof-(header|title|steps|task|path|delete|folder-open|folder-reveal)$/,
    within: 6,
    prop: /^(y|text centre y)$/,
    reason: 'GPUI marks the whole title bar and the web its inner row, 6px further down',
  },
  {
    state: /^(proof-window|colour-band--proof-window)/,
    testid: /^proof-header$/,
    within: 12,
    prop: /^h$/,
    reason: 'GPUI marks the whole title bar and the web its inner row, 6px less on either side',
  },
  {
    state: /^proof-window/,
    testid: /^proof-step-description$/,
    within: 5,
    prop: /^(y|h|text centre y)$/,
    reason: "the web's heading box holds its padding and GPUI's mark the words alone",
  },
  {
    state: /^proof-window/,
    testid: /^proof-step-description$/,
    prop: /^w$/,
    reason: "the web's heading box takes the row and GPUI's mark the words, compared by themselves",
  },
  {
    state: /^docker/,
    testid: /^docker-show-stopped$/,
    web: /^(14|4|1|#33333a|#c4c4cc|no)$/,
    prop: /^(w|h|background|radius|text|border .*)$/,
    reason: 'GPUI marks the box with its label, one focus target, and the web the 14px box alone',
  },
  {
    state: /^operations/,
    testid: /^op-detail-line$/,
    within: 27,
    prop: /^h$/,
    reason: "the web's step line wraps its stderr box; GPUI draws the box after the line",
  },
  {
    state: /^operations/,
    testid: /^op-detail-line$/,
    text: /^fatal: /,
    web: /^yes$/,
    prop: /^text$/,
    reason: 'the words of that stderr box, which GPUI names op-detail-error',
  },
  {
    state: /^colour-band--operations/,
    testid: /^op-connection-cell$/,
    within: 9,
    prop: /^(x|w|h|text left|text right)$/,
    reason: 'the web marks the words inside the chip, GPUI the chip with its 4px padding',
  },
  {
    state: /^colour-band--operations/,
    testid: /^op-connection-cell$/,
    web: /^0$/,
    gpui: /^4$/,
    prop: /^radius$/,
    reason: 'the web marks the words inside the chip, GPUI the chip with its corners',
  },
  // Shell.
  {
    testid: /^(dialog-body|approvals-dialog-(title|close)|approval-chord-(approve|deny)-shortcut)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'parts the web specs reach by role or class; GPUI marks them, drawing nothing extra',
  },
];
