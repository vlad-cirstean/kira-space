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
    testid: /^editor-list(-row)?$/,
    prop: /^(x|w|h|text)$/,
    reason:
      "the completion menu is gpui-component's: its width, row height and missing kind icons are its own",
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
    testid:
      /^(connection-state|live-announcements|git-toolbar|refresh-button|badge(-current)?|file-tree-list|repo-graph-split(-(pane|handle)-\d)?)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'hooks the web specs reach by role or class; GPUI marks them, drawing nothing extra',
  },
  {
    testid: /^grid-canvas$/,
    web: /^yes$/,
    gpui: /^no$/,
    prop: /^present$/,
    reason: "SlickGrid's own canvas element; GPUI's list draws the rows itself",
  },
  {
    testid: /^menu-item-(open|remove)-shortcut$/,
    prop: /^(text|x|w|text left|text right|text centre y)$/,
    reason: 'the web run forces the macOS glyphs; GPUI prints the chord names of the Linux host',
  },
  {
    testid:
      /^(repo-review-host|branch-filter-group|branch-rows|branch-section|branch-tab-(branches|tags|stashes|worktrees)|tab-activate)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason:
      'wrappers and tab hooks the web reaches by role; GPUI marks them, drawing nothing extra',
  },
  // Agents.
  // API and variables.
  // Operations and special windows.
  {
    state: /^(automations|docker|proof-window)/,
    testid:
      /^(run-dialog-title|dialog-body|card|var-chip|automations-panel-title|script-row-name|disclosure-trigger|inline-state|run-start-shortcut|docker-panel-title|docker-sections?|docker-group-toggle|docker-tab|docker-detail-copy-id|docker-env-copy|key-value-(list|row)|markdown-(table|row|column-header|cell))$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason:
      'hooks the web specs reach by role or tag, or elements the web leaves unnamed; GPUI marks them, drawing nothing extra',
  },
  {
    testid: /^run-start$/,
    prop: /^(text|x|w)$/,
    reason: 'the web run forces the macOS glyphs; GPUI prints the chord names of the Linux host',
  },
  {
    state: /^proof-window/,
    testid: /^proof-markdown$/,
    gpui: /^#1b1b1e$/,
    prop: /^text colour$/,
    reason:
      'the text view records no text, so GPUI states a copy in an unseen colour; the drawn words are in the picture',
  },
  {
    state: /^proof-window/,
    testid: /^proof-markdown$/,
    prop: /^(text left|text right|text centre y|text weight)$/,
    reason:
      'the stated copy is one unstyled run of the source, so its line places and weights are not those drawn',
  },
  {
    state: /^proof-window/,
    testid: /^diagram-(bar|slice)$/,
    gpui: /^1$/,
    prop: /^(w|h)$/,
    reason: 'GPUI draws the diagram as one picture; these marks are 1px stubs that state the count',
  },
  {
    state: /^proof-window/,
    testid: /^diagram-(bar|slice)$/,
    prop: /^(x|y|opacity|radius|background)$/,
    reason: 'GPUI draws the diagram as one picture; these marks are 1px stubs that state the count',
  },
  {
    testid: /^docker-row-(name|image)$/,
    prop: /^w$/,
    reason:
      "the web's span shrinks to its words and GPUI's cell takes the column; the words sit alike",
  },
  {
    state: /^(automations|colour-band|docker|operations|proof-window)/,
    testid:
      /^(console-result-header-cell|docker-logs-filter-group|document-head|input-group-addon|op-command-cell|op-detail-copy-command|op-detail-copy-error|op-kind-cell|ops-clear|ops-filter-group|ops-head-cell|ops-list|ops-tab|proof-step-tabs|restore-badge|restore-dialog-title|run-param-label|script-row-name|status-dot)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'elements the web specs reach by role or tag; GPUI marks them, drawing nothing extra',
  },
  {
    testid: /^console-result-(cell|gutter-cell)$/,
    prop: /^border /,
    reason:
      'the GPUI grid rules its lines as one layer, not as borders of each cell; the pictures show the same lines',
  },
  {
    testid: /^console-result-row$/,
    prop: /^(x|y|w|visible [xywh])$/,
    reason:
      'the web grid recycles row nodes, so rows pair by DOM order, not by place; a GPUI row spans the grid',
  },
  {
    state: /^proof-window/,
    testid: /^editor(-host|-line|-lines)?$/,
    prop: /^(h|w|x|visible x|visible w|text|text string|text colour)$/,
    reason:
      'kira-editor draws its own gutter, height and tree-sitter colours; Monaco text nodes carry no spaces',
  },
  {
    state: /^proof-window/,
    testid: /^proof-diagram$/,
    prop: /^(x|y|w|h|text left|text right|text centre y|text colour|text size)$/,
    reason: 'GPUI draws the diagram as one picture and states its words unseen; the pictures match',
  },
  {
    state: /^(proof-window|colour-band--proof-window)/,
    testid: /^proof-(header|title|steps|task|path|delete|folder-open|folder-reveal)$/,
    prop: /^(x|y|h|text centre y|text)$/,
    reason:
      'GPUI marks the whole title bar and the web its inner row, so parts measure from another top; they sit alike',
  },
  {
    state: /^proof-window/,
    testid: /^proof-step-description$/,
    prop: /^(y|w|h|text centre y)$/,
    reason: "the web's heading box takes the row and GPUI's mark its words; the words sit alike",
  },
  {
    state: /^docker/,
    testid: /^docker-show-stopped$/,
    prop: /^(x|y|w|h|background|radius|text|border .*)$/,
    reason:
      'GPUI marks the whole labeled control, one focus target for box and label; the drawn box is the web size',
  },
  {
    state: /^docker/,
    testid: /^docker-(group|row|row-image|row-name)$/,
    prop: /^(y|h|text centre y)$/,
    reason:
      'the list is one uniform_list with one row height, so a compose group row is as tall as a container row',
  },
  {
    state: /^operations/,
    testid: /^op-detail-line$/,
    prop: /^(h|text)$/,
    reason: "the web's step line wraps its stderr box; GPUI draws the box after the line",
  },
  {
    state: /^(operations|colour-band--operations)/,
    testid: /^op-connection-cell$/,
    prop: /^(x|w|h|radius|text left|text right)$/,
    reason: 'the web marks the words inside the chip, GPUI the chip; the drawn chips match',
  },
  {
    state: /^operations/,
    testid: /^(op-row|op-detail|op-detail-command|op-detail-error)$/,
    prop: /^(w|visible w)$/,
    reason: "the web's list reserves 12px for its scrollbar; GPUI's thumb draws over the rows",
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
