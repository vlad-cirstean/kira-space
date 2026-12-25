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
  {
    state: /^docker/,
    testid:
      /^docker-(action-(start|stop|restart)|summary|tab-(terminal|stats|inspect|edit)|section-(containers|images|volumes|networks)|logs-(clear|copy|filter|tail(--1|-5000)?))$/,
    within: 4,
    prop: /^(x|w|text left|text right|visible x|visible w)$/,
    reason: 'GPUI snaps boxes to whole pixels and the web keeps fractions, adding up along a row',
  },
  {
    state: /^docker--docker-logs|^docker-module--docker-logs/,
    testid: /^icon$/,
    web: /^493\./,
    within: 4,
    prop: /^x$/,
    reason: 'GPUI snaps boxes to whole pixels and the web keeps fractions, adding up along a row',
  },
  {
    state: /^(operations|colour-band--operations)/,
    testid: /^(ops-(background|facet|tab-error)|op-source-cell)$/,
    within: 1.7,
    prop: /^x$/,
    reason: 'GPUI snaps boxes to whole pixels and the web keeps fractions, adding up along a row',
  },
  {
    state: /^operations/,
    testid: /^op-action-copy-(command|details|error)$/,
    within: 1.6,
    prop: /^text visible [yh]$/,
    reason: 'GPUI snaps boxes to whole pixels and the web keeps fractions, adding up along a row',
  },
  {
    state: /^automations/,
    testid: /^(run-command|run-folder|run-preview|run-start)$/,
    within: 1.6,
    prop: /^(y|h)$/,
    reason: 'the web lines are 19.5px and GPUI snaps them to 18, moving what follows',
  },
  {
    state: /^automations/,
    testid: /^\(root\)$/,
    web: /^225\./,
    within: 1.6,
    prop: /^h$/,
    reason: 'GPUI snaps boxes to whole pixels and the web keeps fractions, adding up along a row',
  },
  {
    state: /^docker/,
    testid: /^docker-env-row$/,
    within: 6,
    prop: /^y$/,
    reason: 'the web rows are 22.5px and GPUI snaps them to 22, adding up down the list',
  },
  {
    state: /^docker/,
    testid: /^docker-overview$/,
    within: 6,
    prop: /^text centre y$/,
    reason: 'the web rows are 22.5px and GPUI snaps them to 22, adding up down the list',
  },
  {
    state: /^docker/,
    testid: /^docker-overview$/,
    within: 7,
    prop: /^text right$/,
    reason:
      'gpui 0.3 has no letter spacing, so words the web tracks are narrower and what follows starts sooner',
  },
  {
    state: /^docker/,
    testid: /^(docker-endpoint-chip|docker-env-value|docker-panel)$/,
    within: 10,
    prop: /^(x|w|text right)$/,
    reason:
      'gpui 0.3 has no letter spacing, so words the web tracks are narrower and what follows starts sooner',
  },
  {
    state: /^docker/,
    testid: /^icon$/,
    web: /^72\./,
    within: 3.1,
    prop: /^x$/,
    reason:
      'gpui 0.3 has no letter spacing, so words the web tracks are narrower and what follows starts sooner',
  },
  {
    state: /^docker/,
    testid: /^\(root\)$/,
    web: /^58\./,
    within: 7,
    prop: /^text right$/,
    reason:
      'gpui 0.3 has no letter spacing, so words the web tracks are narrower and what follows starts sooner',
  },
  {
    state: /^docker/,
    testid: /^docker-panel$/,
    text: /^Show stopped$/,
    web: /^yes$/,
    gpui: /^no$/,
    prop: /^text$/,
    reason: 'GPUI marks the labeled control, which takes the words from the panel',
  },
  {
    state: /^docker/,
    testid: /^(docker-group-icon|icon)$/,
    web: /^7\.5$/,
    within: 9,
    prop: /^y$/,
    reason:
      'the list is one uniform_list with one row height, so a compose group row is as tall as a container row',
  },
  {
    state: /^docker/,
    testid: /^docker-section-networks$/,
    prop: /^(text|visible w|text visible [ywh])$/,
    reason: 'the last section overflows the 260px panel; the two clip its hidden words differently',
  },
  {
    state: /^docker/,
    testid: /^docker-section-count$/,
    web: /^yes$/,
    gpui: /^no$/,
    prop: /^present$/,
    reason: 'the Networks count lies wholly outside the panel, where GPUI records no mark',
  },
  {
    state: /^docker/,
    testid: /^docker-row$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^text$/,
    reason: 'the web leaves the row text on its unmarked spans',
  },
  {
    state: /^docker/,
    testid: /^(tree-twisty|lucide-icon)$/,
    web: /^yes$/,
    gpui: /^no$/,
    prop: /^present$/,
    reason: 'web-only hooks around the chevron and check glyphs GPUI draws unwrapped',
  },
  {
    state: /^operations/,
    testid: /^key-value-(list|row)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'hooks the web specs reach by role or tag; GPUI marks them, drawing nothing extra',
  },
  {
    state: /^operations/,
    testid: /^scroll-thumb-y$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: "GPUI draws its own thumb; the web's scrollbar is the browser's",
  },
  {
    state: /^operations/,
    testid: /^error-tone$/,
    web: /^yes$/,
    gpui: /^no$/,
    prop: /^present$/,
    reason: 'a web-only colour hook; the error text colour is compared on the text itself',
  },
  {
    state: /^operations/,
    testid: /^op-detail-stderr$/,
    prop: /^present$/,
    reason:
      'the web nests the stderr box in the step line and GPUI draws it after, so the trees never pair them',
  },
  {
    state: /^operations/,
    testid: /^(op-copy|icon|op-detail-line)$/,
    web: /^(1354|1357|1237\.|1283|1276\.|1316)/,
    within: 13.1,
    prop: /^(x|w|text left|text right)$/,
    reason: "the web's scrollbar takes 12px of the row; GPUI's thumb draws over it",
  },
  {
    state: /^operations/,
    testid: /^op-detail$/,
    within: 4,
    prop: /^text right$/,
    reason: 'GPUI snaps boxes to whole pixels and the web keeps fractions, adding up along a row',
  },
  {
    state: /^operations/,
    testid: /^op-detail-error$/,
    prop: /^text right$/,
    reason: 'the web records the words and GPUI the wrapped text box',
  },
  {
    state: /^automations/,
    testid: /^path-chip$/,
    prop: /^(text|text right|text string)$/,
    reason: 'the web splits the path into two text nodes and GPUI draws one',
  },
  {
    state: /^automations/,
    testid: /^run-folder$/,
    prop: /^text string$/,
    reason:
      'GPUI keeps the space before the folder link in the sentence; the web ends the node there',
  },
  {
    state: /^automations/,
    testid: /^(runs-toggle|\(root\))$/,
    web: /^(77\.|38\.)/,
    within: 5,
    prop: /^text right$/,
    reason:
      'gpui 0.3 has no letter spacing, so words the web tracks are narrower and what follows starts sooner',
  },
  {
    state: /^automations/,
    testid: /^runs-empty$/,
    prop: /^text right$/,
    reason: 'the web records the first wrapped line and GPUI the text box',
  },
  {
    state: /^automations|^colour-band--automations/,
    testid: /^(script-list|\(root\))$/,
    web: /^(42\.5|127\.5)$/,
    prop: /^h$/,
    reason:
      "the web's list is as tall as its rows and GPUI's fills the panel; nothing is drawn by it",
  },
  {
    state: /automations/,
    testid: /^virtual-list$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'GPUI marks its virtual list; the web list is plain elements',
  },
  {
    state: /^colour-band--automations-script-row/,
    testid: /^script-s-a$/,
    prop: /^border /,
    reason: 'the web draws the ring as a box shadow, which the dump does not record as a border',
  },
  {
    state: /^(proof-window|colour-band--proof-window)/,
    testid: /^icon$/,
    web: /^3$/,
    gpui: /^9$/,
    prop: /^y$/,
    reason:
      'GPUI marks the whole title bar and the web its inner row, so the glyph measures from another top',
  },
  {
    state: /^(proof-window|colour-band--proof-window)/,
    testid: /^proof-header$/,
    within: 3,
    prop: /^text (left|right)$/,
    reason: 'GPUI snaps boxes to whole pixels and the web keeps fractions, adding up along a row',
  },
  {
    state: /^proof-window/,
    testid: /^tab$/,
    within: 11,
    prop: /^text right$/,
    reason:
      'a cut label ends at another glyph: GPUI shortens by whole characters before its ellipsis',
  },
  {
    state: /^proof-window/,
    testid: /^tab$/,
    within: 2,
    prop: /^x$/,
    reason: 'GPUI snaps boxes to whole pixels and the web keeps fractions, adding up along a row',
  },
  {
    state: /^proof-window/,
    testid: /^(tab-strip-row|tab-strip-wrapper|tab-title|tree-label|suggest-row-main)$/,
    web: /^yes$/,
    gpui: /^no$/,
    prop: /^present$/,
    reason: 'web-only wrappers and label hooks; GPUI draws the label inside the tab or row',
  },
  {
    state: /^proof-window/,
    testid: /^console-result-grid$/,
    web: /^yes$/,
    gpui: /^no$/,
    prop: /^present$/,
    reason: "the web's grid wrapper round its virtual list; GPUI marks the list alone",
  },
  {
    state: /^proof-window/,
    testid: /^virtual-list$/,
    within: 8,
    prop: /^visible [xywh]$/,
    reason:
      'GPUI insets the scroll viewport by 4px and the web pads inside it; the rows land alike',
  },
  {
    state: /^proof-window/,
    testid: /^console-result-doc-row$/,
    web: /^(90|54)$/,
    gpui: /^(88|52)$/,
    prop: /^h$/,
    reason:
      "the web's row box is 2px taller than its virtual list slot and the next row covers it; GPUI's row is the slot",
  },
  {
    state: /^proof-window/,
    testid: /^console-result-gutter-cell$/,
    web: /^#212125$/,
    gpui: /^#1b1b1e$/,
    prop: /^background$/,
    reason:
      'rows pair by DOM order in a recycling grid, pairing a gutter cell with the empty one past the last row',
  },
  {
    state: /^proof-window/,
    testid: /^console-result-cell$/,
    prop: /^text visible [xw]$/,
    reason: 'rows and cells pair by DOM order in a recycling grid, not by column',
  },
  {
    state: /^proof-window/,
    testid: /^grid-(canvas|host|focus|null)$/,
    prop: /^(h|w|y|visible w|present|text)$/,
    reason:
      'SlickGrid recycles and sizes its own canvas; the GPUI grid marks its parts its own way, and the pictures match',
  },
  {
    state: /^proof-window/,
    testid: /^editor-(native-input|lines?|host)$/,
    prop: /^(h|w|x|y|text|visible [xywh]|text visible [yh])$/,
    reason:
      "Monaco's hidden textarea and line layers; kira-editor marks its whole input, and the pictures match",
  },
  {
    state: /^proof-window/,
    testid: /^proof-markdown$/,
    prop: /^text$/,
    reason: 'the stated copy is one run of the source, so its words split unlike those drawn',
  },
  {
    state: /^proof-window/,
    testid: /^document-body$/,
    web: /^28$/,
    gpui: /^26$/,
    prop: /^y$/,
    reason:
      "the web's proof head measures 28px and its console rows 26px, which the row height spec states; GPUI has one head height",
  },
  // Shell.
];
