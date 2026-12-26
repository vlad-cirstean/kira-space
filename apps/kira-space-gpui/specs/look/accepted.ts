// Differences kept on purpose, one section per area. A row names what it covers and why, down to
// the GPUI value or a bound, so it hides nothing that goes wrong later; one that matches nothing
// any more fails the run.

interface Row {
  state?: RegExp;
  /** The paired parent's test id. */
  under?: RegExp;
  /** The web value. */
  web?: RegExp;
  /** The GPUI value. */
  gpui?: RegExp;
  /** The most two numbers may differ. */
  within?: number;
  /** Accepts only while, in one state, the test id is lone on each side equally often. */
  mirrored?: boolean;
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
  {
    state: /^(api-grpc-response--http-response-diff|definition-view--definition-structure)$/,
    testid: /^(http-diff-header-table|definition-[a-z]+-table|table-header|table-head|table-cell)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'the shared table marks its head and cells; the web table carries no test id on them',
  },
  {
    state: /^api-grpc-response--http-response-history$/,
    testid: /^badge$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'the method badge of a history row; the web one carries no test id and both draw it',
  },
  // Operations and special windows.
  {
    testid: /^docker-detail-header$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: "the shared head marks itself; the web's DetailHeader carries no test id there",
  },
  {
    state: /^(automations|docker-restore)/,
    testid:
      /^(run-dialog-title|run-start-shortcut|var-chip|card|dialog-body|restore-badge|restore-dialog-title|automations-panel-title|script-row-name|disclosure-trigger|inline-state)$/,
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
    web: /^#d4d4d8$/,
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
    gpui: /^225$/,
    prop: /^x$/,
    reason: "a slice's mark is one point at the centre it turns about, on the drawn picture",
  },
  {
    state: /^proof-window/,
    testid: /^diagram-slice$/,
    gpui: /^233$/,
    prop: /^y$/,
    reason: "a slice's mark is one point at the centre it turns about, on the drawn picture",
  },
  {
    state: /^proof-window/,
    testid: /^diagram-slice$/,
    web: /^0\.7$/,
    gpui: /^1$/,
    prop: /^opacity$/,
    reason: 'the point mark carries no opacity; the slice on the picture does',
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
    within: 24,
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
    web: /^1382$/,
    gpui: /^(137|152|188|238)$/,
    prop: /^(w|visible w)$/,
    reason: 'a Monaco line box spans the editor and a GPUI one its words; neither paints',
  },
  {
    state: /^proof-window/,
    testid: /^editor-line$/,
    web: /^(select\d+asline_\d+,|selectid,name,tagsfromorders)$/,
    gpui: /^select (\d+ as line_\d+,|id, name, tags from orders)$/,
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
    web: /^(-600|4480)$/,
    gpui: /^(0|579)$/,
    prop: /^(y|h)$/,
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
    within: 6.5,
    prop: /^(y|h|text centre y)$/,
    reason: "the web's heading box holds its padding and GPUI's mark the words alone",
  },
  {
    state: /^proof-window/,
    testid: /^proof-step-description$/,
    web: /^1(295\.14|309\.44|318\.44)$/,
    gpui: /^(44|79|87|106|1156)$/,
    prop: /^w$/,
    reason: "the web's heading box takes the row and GPUI's mark the words, compared by themselves",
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
    under: /^docker-logs$/,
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
    state: /^automations-panel--run-dialog$/,
    testid: /^\(root\)$/,
    web: /^225\./,
    within: 1.6,
    prop: /^h$/,
    reason: 'GPUI snaps boxes to whole pixels and the web keeps fractions, adding up along a row',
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
    under: /^docker-endpoint-chip$/,
    web: /^72\./,
    within: 3.1,
    prop: /^x$/,
    reason:
      'gpui 0.3 has no letter spacing, so words the web tracks are narrower and what follows starts sooner',
  },
  {
    state: /^docker-module--docker-images$/,
    testid: /^\(root\)$/,
    web: /^58\./,
    within: 7,
    prop: /^text right$/,
    reason:
      'gpui 0.3 has no letter spacing, so words the web tracks are narrower and what follows starts sooner',
  },
  {
    state: /^docker/,
    testid: /^docker-section-networks$/,
    web: /^(0|3\.5|7\.56|11|15|55\.4|79\.98|yes)$/,
    gpui: /^(2|5|13|18|no)$/,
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
    web: /^(yes|no)$/,
    gpui: /^(yes|no)$/,
    prop: /^present$/,
    mirrored: true,
    reason:
      'the web nests the stderr box in the step line and GPUI draws it after, so the trees never pair them',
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
    web: /^204$/,
    gpui: /^1310$/,
    prop: /^text right$/,
    reason: 'the web records the words and GPUI the wrapped text box',
  },
  {
    state: /^automations/,
    testid: /^path-chip$/,
    text: /^rec-1$/,
    web: /^yes$/,
    gpui: /^no$/,
    prop: /^text$/,
    reason: 'the web splits the path into two text nodes and GPUI draws one',
  },
  {
    state: /^automations/,
    testid: /^path-chip$/,
    web: /^\/kira\/automations\/$/,
    gpui: /^\/kira\/automations\/rec-1$/,
    prop: /^text string$/,
    reason: 'the web splits the path into two text nodes and GPUI draws one',
  },
  {
    state: /^automations/,
    testid: /^path-chip$/,
    text: /^\/kira\/automations\/$/,
    within: 34,
    prop: /^text right$/,
    reason: 'the web splits the path into two text nodes and GPUI draws one',
  },
  {
    state: /^automations/,
    testid: /^run-folder$/,
    web: /^Kira scripts folder at$/,
    gpui: /^Kira scripts folder at $/,
    prop: /^text string$/,
    reason:
      'GPUI keeps the space before the folder link in the sentence; the web ends the node there',
  },
  {
    state: /^automations-panel--runs-panel$/,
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
    within: 19,
    prop: /^text right$/,
    reason: 'the web records the first wrapped line and GPUI the text box',
  },
  {
    state: /^automations-panel--runs-panel$/,
    testid: /^script-list$/,
    web: /^42\.5$/,
    gpui: /^715$/,
    prop: /^h$/,
    reason:
      "the web's list is as tall as its rows and GPUI's fills the panel; nothing is drawn by it",
  },
  {
    state: /^colour-band--automations-script-rows$/,
    testid: /^\(root\)$/,
    web: /^127\.5$/,
    gpui: /^615$/,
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
    web: /^(0|null)$/,
    gpui: /^(1|#d4d4d8)$/,
    prop: /^border /,
    reason: 'the web draws the ring as a box shadow, which the dump does not record as a border',
  },
  {
    state: /^(proof-window|colour-band--proof-window)/,
    testid: /^icon$/,
    under: /^proof-header$/,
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
    testid: /^grid-(host|null|focus)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^(present|text)$/,
    reason: 'the GPUI grid marks parts SlickGrid leaves unnamed; both draw them',
  },
  {
    state: /^proof-window/,
    testid: /^grid-canvas$/,
    web: /^739$/,
    gpui: /^751$/,
    prop: /^h$/,
    reason: 'SlickGrid sizes its canvas to the viewport and the GPUI grid to its rows',
  },
  {
    state: /^proof-window/,
    testid: /^editor-lines$/,
    web: /^736$/,
    gpui: /^240$/,
    prop: /^h$/,
    reason: "Monaco's line layer is as tall as the text and kira-editor's mark as the box shown",
  },
  {
    state: /^proof-window/,
    testid: /^editor-line$/,
    text: /^select13asline_13,$/,
    within: 16,
    prop: /^text visible [yh]$/,
    reason: "the line the box's edge cuts, which the two clip differently",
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
  {
    state: /^(proof-window|colour-band--proof-window)/,
    testid: /^proof-(task|steps|path)$/,
    within: 1.7,
    prop: /^x$/,
    reason: 'GPUI snaps boxes to whole pixels and the web keeps fractions, adding up along a row',
  },
  // API views.
  {
    state: /^(variables|colour-band--api)/,
    testid: /^matrix-cell-token-env-\d+$/,
    web: /^72\./,
    within: 11,
    prop: /^text right$/,
    reason: 'gpui 0.3 has no letter spacing, so the tracked mask dots are narrower',
  },
  {
    state: /request-variables$/,
    testid: /^request-variables-all$/,
    within: 31,
    prop: /^(x|w)$/,
    reason: 'as much wider as the words Ctrl+Alt+E are than ⌥⌘E; its right edge stays',
  },
  {
    state: /request-variables$/,
    testid: /^request-variables-all(-shortcut)?$/,
    web: /^(yes|no)$/,
    gpui: /^(yes|no)$/,
    prop: /^(text|present)$/,
    reason:
      'web runs as macOS and draws ⌥⌘E; GPUI prints the chord of the Linux host in a chip of its own',
  },
  // Editor in API states.
  {
    state: /^api-grpc-response--http-response-diff$/,
    testid: /^diff-editor$/,
    web: /^#141416$/,
    gpui: /^#1b1b1e$/,
    prop: /^background$/,
    reason:
      'Monaco paints its fill on inner layers the web mark misses; a pixel of each picture is #1b1b1e',
  },
  // Shell.
  {
    testid: /^(dialog-body|approvals-dialog-(title|close)|approval-chord-approve-shortcut)$/,
    web: /^no$/,
    gpui: /^yes$/,
    prop: /^present$/,
    reason: 'parts the web specs reach by role or class; GPUI marks them, drawing nothing extra',
  },
];
