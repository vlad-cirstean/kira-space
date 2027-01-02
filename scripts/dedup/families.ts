/**
 * Concern families: a function, method or component belongs to a family when its name or body
 * matches. A match whose body does not use the family's library is hand-rolled.
 * Units come from `extractUnits` (no CodeGraph index needed, so CI can run the ratchet).
 */

export interface Rule {
  name?: RegExp;
  body?: RegExp;
  /** Paths where the family's owner lives; matches there are the sanctioned implementation. */
  notIn?: RegExp;
  /** Matched against all units of a file together, so one rule may read two functions. */
  wholeFile?: boolean;
}

export interface Family {
  id: string;
  go?: Rule;
  ts?: Rule;
  rs?: Rule;
  lib?: { go?: RegExp; ts?: RegExp; rs?: RegExp };
}

export interface Unit {
  name: string;
  file: string;
  start: number;
  end: number;
  lang: 'go' | 'ts' | 'rs';
  body: string;
}

const n = (src: string): RegExp => new RegExp(src, 'i');

/** Every file but the source of a crate of the Rust backend that is built on its base. */
const NOT_A_RUST_SERVICE = /^(?!(?:.*\/)?crates\/kira-(?:assembly|headless|svc-[^/]+)\/src\/)/;

export const FAMILIES: readonly Family[] = [
  {
    id: 'debounce',
    go: {
      name: n('debounce|throttle|coalesce'),
      body: /time\.AfterFunc|\.Reset\(/,
      // A one-shot cut on a wait budget that only runs down: no quiet period, so no `Debouncer`.
      notIn: /(?:^|\/)internal\/drainread\//,
    },
    ts: {
      name: n('debounce|throttle|coalesce'),
      body: /setTimeout[\s\S]*clearTimeout|clearTimeout[\s\S]*setTimeout/,
    },
    rs: {
      name: n('debounce|throttle|coalesce'),
      // A timer task kept in a field: replacing it cancels the run before.
      body: /\.\w+\s*=\s*(?:Some\(\s*)?cx\.spawn(?:_in)?\([\s\S]*?\.timer\(/,
      // Owns the GPUI app's timers (below `kira-core` so every crate reaches them).
      notIn: /(?:^|\/)crates\/kira-ui\/src\/timer/,
    },
    lib: {
      go: /fswatch\.NewDebouncer/,
      ts: /useDebounceFn|useThrottleFn|watchDebounced|refDebounced|useTimeoutFn/,
    },
  },
  {
    id: 'exit-drain',
    go: {
      // The wall-clock cut on a read after the child exited.
      body: /Set(?:Read)?Deadline\(\s*time\.Now\(\)\.Add\(\s*[\w.]*[Dd]rain/,
      notIn: /(?:^|\/)internal\/drainread\//,
    },
  },
  {
    id: 'retry',
    go: { name: n('retry|backoff|attempt'), body: /attempts?\w*\+\+|attempts?\w*\s*<\s*\w+/i },
    ts: { name: n('retry|backoff|attempt'), body: /attempts?\w*\s*(?:\+\+|\+=\s*1)/i },
    // A sleep that doubles its own wait. Names are left out: a retry button is no loop.
    rs: {
      body: /^(?=[\s\S]*\bsleep\()(?=[\s\S]*(?:\*=\s*2\b|\.saturating_mul\(2\)|\*\s*2\)\.min\())/,
    },
    lib: { go: /cenkalti\/backoff/, rs: /\bbackon::|\.retry\(/ },
  },
  {
    id: 'pagination',
    go: { name: n('cursor|nextpage|pagetoken|paginate'), body: /LIMIT\s+.*OFFSET/i },
    ts: { name: n('cursor|nextpage|pagetoken|paginate'), body: /LIMIT\s+.*OFFSET/i },
  },
  {
    id: 'id-gen',
    go: { name: n('newid|genid|nanoid|uuid'), body: /rand\.Read\(/ },
    ts: { name: n('newid|genid|nanoid|uuid'), body: /crypto\.randomUUID\(/ },
    rs: {
      name: n('new_?id|gen_?id|next_?id|nanoid|uuid'),
      body: /Uuid::new_v|getrandom::|rand::/,
      // Own the Rust ids and random bytes.
      notIn: /(?:^|\/)crates\/kira-base\/src\/(?:ids|random)\.rs$/,
    },
    lib: {
      go: /internal\/ids|\bids\.New/,
      ts: /@shared\/ids/,
      rs: /\bkira_base::ids|\bids::new_/,
    },
  },
  {
    id: 'error-map',
    go: {
      name: n('toerr|maperr|errortext|aserror|ipcerr'),
      body: /errors\.As\([\s\S]*errors\.As\(/,
    },
    ts: { name: n('toerr|maperr|errortext|aserror|ipcerr'), body: /switch\s*\(\s*[\w.]*code\s*\)/ },
    // A service fails with `ServiceError`; the base turns it into the wire shape.
    rs: { body: /(?<!->\s*)\bWireError\s*\{/, notIn: NOT_A_RUST_SERVICE },
    lib: { go: /\bipcerr\./ },
  },
  {
    id: 'quote-escape',
    go: { name: n('quote|escape|unescape|sanitize') },
    ts: { name: n('quote|escape|unescape|sanitize') },
    rs: {
      name: n('quote_?(literal|string)|escape_?sql|sql_?escape'),
      notIn: /(?:^|\/)crates\/kira-studio\/src\/sql\//,
    },
    lib: { go: /strconv\.Quote/, rs: /\bsql::quote_literal\b/ },
  },
  {
    id: 'redact',
    go: {
      name: n('^redact(?:text|json|argv)$'),
      notIn: /(?:^|\/)internal\/redact\//,
    },
    lib: { go: /\bredact\.(?:Text|JSON|Argv)\(/ },
  },
  {
    id: 'sql-ident',
    go: {
      name: n('quoteident|quoteidentifier|escapeident'),
      body: /"\\""\s*\+[^\n]*\+\s*"\\""|`"`\s*\+[^\n]*\+\s*`"`|"`"\s*\+[^\n]*\+\s*"`"/,
    },
    ts: { name: n('quoteident|quoteidentifier|escapeident') },
    rs: {
      name: n('quote_?ident|escape_?ident'),
      notIn: /(?:^|\/)crates\/kira-studio\/src\/sql\//,
    },
    lib: { rs: /\bsql::quote_ident\b/ },
  },
  {
    id: 'json',
    go: { name: n('tojson|mustjson|parsejson|safejson') },
    ts: {
      name: n('tojson|mustjson|parsejson|safejson'),
      body: /try\s*\{[\s\S]*JSON\.parse[\s\S]*\}\s*catch/,
    },
  },
  {
    id: 'json-pretty',
    // Printing parsed JSON rounds numbers to `f64`; `beautify` keeps each as typed.
    rs: { body: /\bto_(?:string|vec|writer)_pretty\b/ },
    lib: { rs: /\b(?:beautify::(?:indent|pretty)_json|json::indent)\b/ },
  },
  {
    id: 'go-json',
    rs: {
      body: /\\u003c/i,
      notIn: /(?:^|\/)crates\/kira-base\/src\/json\.rs$/,
    },
  },
  {
    id: 'path-glob',
    go: {
      name: n('glob|normalizepath|relpath|iswithin|isunder|matchpath'),
      body: /strings\.HasPrefix\([^)]*"\/"\)/,
    },
    ts: { name: n('glob|normalizepath|relpath|iswithin|isunder|matchpath') },
    lib: { go: /filepath\.|path\.Match/ },
  },
  {
    id: 'spawn',
    go: {
      name: n('spawn|runcmd|execcmd|command'),
      body: /exec\.Command(?:Context)?\(/,
      notIn: /(?:^|\/)internal\/(?:shell|execcmd)\//,
    },
    ts: { name: n('spawn|runcmd|execcmd') },
    rs: {
      name: n('run_?cmd|exec_?cmd'),
      body: /\bCommand::new\(/,
      // Owns the sidecar child.
      notIn: /(?:^|\/)crates\/kira-backend\/src\//,
    },
  },
  {
    id: 'cache',
    go: {
      name: n('cache|lru|memo'),
      body: /sync\.(?:RW)?Mutex[\s\S]*map\[|map\[[\s\S]*\.Lock\(\)/,
    },
    ts: { name: n('cache|lru|memo'), body: /new Map\(\)[\s\S]*(?:ttl|expire|evict|\.delete\()/i },
    rs: {
      name: n('cache|lru|memo'),
      body: /(?:Mutex|RwLock)<(?:Hash|BTree)Map|(?:Hash|BTree)Map[\s\S]*\.(?:pop_first|evict|retain)\(/,
    },
    lib: { ts: /lru-cache/ },
  },
  {
    id: 'singleflight',
    go: {
      name: n('flight|inflight|dedupe'),
      body: /chan struct\{\}[\s\S]*map\[|map\[[\s\S]*chan struct\{\}/,
    },
    ts: { name: n('flight|inflight|dedupe'), body: /pending\w*\s*=\s*new Map/i },
    // A file that shares a boxed future and keeps it in a map.
    rs: {
      wholeFile: true,
      body: /(?=[\s\S]*\.boxed(?:_local)?\(\)\s*\.shared\(\))[\s\S]*\.(?:insert|or_insert\w*)\(/,
      notIn: /(?:^|\/)crates\/kira-service\/src\/flight\.rs$/,
    },
    lib: { go: /singleflight/, rs: /\bFlight\b/ },
  },
  {
    id: 'event-bus',
    go: { name: n('emitter|bus|subscribe|listeners'), body: /subscribers?\w*\s*=\s*append\(/i },
    ts: {
      name: n('emitter|bus|subscribe|listeners'),
      body: /listeners?\.(?:add|push)\([\s\S]*listeners?\.(?:delete|splice)/i,
    },
    // A service emits through its context, which keeps the one queue in order.
    rs: { body: /(?<!->\s*|\b(?:struct|enum|impl)\s+)\bEvent\s*\{/, notIn: NOT_A_RUST_SERVICE },
  },
  {
    // A task of the Rust backend starts through `Ctx::spawn` or `Ctx::blocking`, which track it.
    // The runner daemon has its own runtime: a runner crate reaches no service crate.
    id: 'backend-task',
    rs: {
      body: /\btokio::(?:task::)?spawn\w*|\bruntime::Builder\b|\bRuntime::new\b/,
      notIn:
        /(?:^|\/)crates\/(?:(?:kira-service|kira-runner-daemon)\/src\/runtime\.rs$|kira-headless\/tests\/)/,
    },
  },
  {
    id: 'lock-poison',
    // Taking a poisoned lock's data is one decision, made in one place.
    rs: {
      body: /\bPoisonError::into_inner\b/,
      notIn: /(?:^|\/)crates\/kira-base\/src\/sync\.rs$/,
    },
  },
  {
    // The plain forms `backend-task` cannot see, in the crates built on the service base.
    id: 'backend-thread',
    rs: {
      body: /(?<!tokio::)\b(?:thread|task)::(?:spawn\w*|Builder)\b|\bJoinSet\b/,
      notIn:
        /^(?!(?:.*\/)?crates\/kira-(?:assembly|service|svc-[^/]+)\/src\/)|(?:^|\/)crates\/kira-service\/src\/(?:runtime|host|backend)\.rs$/,
    },
  },
  {
    // Two host calls at once can swap a note and its clear: one lane makes them.
    id: 'desktop-note',
    rs: {
      body: /\bnotify_(?:show|clear)\s*\(/,
      notIn:
        /^(?!(?:.*\/)?crates\/kira-(?:assembly|service|svc-[^/]+)\/src\/)|(?:^|\/)crates\/kira-svc-prompts\/src\/note\.rs$/,
    },
  },
  {
    id: 'polling',
    go: { name: n('poll|interval|ticker'), body: /time\.NewTicker\(/ },
    ts: { name: n('poll|interval|ticker'), body: /setInterval\(/ },
    lib: { ts: /useIntervalFn|useTimeoutPoll/ },
  },
  {
    id: 'file-watch',
    go: {
      name: n('watch(?:er)?'),
      body: /fsnotify\./,
      notIn: /(?:^|\/)internal\/fswatch\//,
    },
    ts: { name: n('watch(?:er)?') },
    rs: {
      // Not a bare `notify::`: a crate may have its own module of that name.
      body: /\bnotify::(?:\{|recommended_watcher|\w*Watcher|Config\b|Event|RecursiveMode)/,
      notIn: /(?:^|\/)crates\/kira-files\/src\/watch\//,
    },
    lib: { go: /internal\/fswatch/, rs: /\bkira_files::watch\b/ },
  },
  {
    id: 'virtualization',
    go: { name: n('virtual|visiblerange|rowheight') },
    ts: {
      name: n('virtual|visiblerange|rowheight'),
      body: /scrollTop\s*\/\s*\w*(?:row|item)?height/i,
    },
  },
  {
    id: 'dialog',
    ts: { name: n('dialog|modal|confirm'), body: /role="dialog"|fixed inset-0/ },
    lib: { ts: /\bDialog\b|AlertDialog/ },
  },
  {
    id: 'form-validate',
    go: { name: n('validate|required|isvalid') },
    ts: { name: n('validate|required|isvalid') },
  },
  {
    id: 'clipboard',
    ts: { name: n('clipboard|copy'), body: /navigator\.clipboard/ },
    lib: { ts: /copyOrReportError/ },
  },
  {
    id: 'format',
    go: {
      name: n('format(?:bytes|size|duration|date|time|relative|count|number)|humanize|plural'),
    },
    ts: {
      name: n('format(?:bytes|size|duration|date|time|relative|count|number)|humanize|plural'),
      body: /Intl\./,
    },
    lib: { ts: /Intl\.|formatBytes/ },
  },
  {
    id: 'truncate',
    go: {
      name: n('truncate|ellipsi[sz]e|shorten|clip'),
    },
    rs: {
      name: n('truncate_(?:message|to)\\b'),
      notIn: /(?:^|\/)crates\/kira-svc-agents\/src\/cut\.rs$/,
    },
    lib: { rs: /\bcut::truncate_(?:message|to)\(|\bcut_to\(/ },
    ts: { name: n('truncate|ellipsi[sz]e|shorten|clip'), body: /…|'\.\.\.'|"\.\.\."/ },
  },
  {
    id: 'case',
    go: {
      name: n('camel|snake|kebab|titlecase|capitali[sz]e'),
      // Owns how Go identifiers become Rust ones.
      notIn: /(?:^|\/)cmd\/genwire\/names\.go$/,
    },
    ts: { name: n('camel|snake|kebab|titlecase|capitali[sz]e') },
  },
  {
    id: 'diff',
    go: { name: n('diff|patch|hunk') },
    ts: { name: n('diff|patch|hunk'), notIn: /^packages\/git-/ },
  },
  {
    id: 'tree',
    go: { name: n('flatten|walktree|buildtree|treerows') },
    ts: {
      name: n('flatten|walktree|buildtree|treerows'),
      body: /children[\s\S]*\w+\([^)]*children/,
    },
  },
  {
    id: 'reorder',
    rs: {
      name: n('^(move_?(id|key|block)|place_?ordered)$'),
      notIn: /kira-ui\/src\/tree\/reorder\.rs|kira-core\/src\/behaviour\/reorder\.rs/,
    },
  },
  {
    id: 'hidden-text',
    rs: {
      // Zero width wraps the text one letter per line, drawn over the neighbours.
      body: /size_0\(\)\s*\.child\(\s*(?:gpui::)?text\(/,
      notIn: /(?:^|\/)crates\/kira-ui\/src\/style\.rs$/,
    },
  },
  {
    id: 'gpui-text-size',
    rs: {
      // A token is the size at the default font: text, its line and its measure take `TextSize`.
      body: /(?:(?:text_size|line_height)\(\s*px\(\s*|f(?:32|64)::from\(\s*|\*\s*)lengths::T_/,
      notIn: /(?:^|\/)crates\/kira-ui\/src\/style\.rs$/,
    },
  },
  {
    id: 'gpui-line-clamp',
    rs: {
      // Clamped text takes `KiraStyle::clamp_lines`: alone, `line_clamp` lets newlines past it.
      body: /\.line_clamp\(/,
      notIn: /(?:^|\/)crates\/kira-ui\/src\/style\.rs$/,
    },
  },
  {
    id: 'gpui-appearance',
    rs: {
      // A row takes `style::row_height`, data text `DATA_FONT`: a token or a family name is the
      // value at the default settings.
      body: /lengths::ROW_HEIGHT\b|\bfont(?:_family)?\(\s*"JetBrains Mono"/,
      // The owner, and the boxes kept at a fixed height.
      notIn:
        /(?:^|\/)crates\/(?:kira-ui\/src\/(?:style|scale|controls\/(?:button|code_block)|forms\/choice|log\/(?:lines|oplog)|picker\/(?:combobox|popover))\.rs|kira-data\/src\/proof\/shot\/|kira-bench\/)/,
    },
  },
  {
    id: 'filter-match',
    rs: {
      body: /to(?:_ascii)?_lowercase\(\)\s*\.contains\((?!\s*")/,
      // Owns the filter; `kira-ui` is below `kira-core`, so it cannot use it.
      notIn:
        /(?:^|\/)crates\/(?:kira-core\/src\/behaviour\/query|kira-ui\/src\/forms\/field_table)\.rs$/,
    },
    lib: { rs: /\b(?:Needle::new|matches_query)\b/ },
  },
  {
    id: 'base-name',
    rs: {
      body: /\.rsplit\('\/'\)\s*\.next\(\)/,
      // `text.rs` owns the cut. `kira-ui` is below `kira-core`. `kira-ade-state` does not depend on
      // it, and one line does not justify that edge. `curl.rs` cuts a shell command name, and
      // `path.rs` a `kind:name` path.
      notIn:
        /(?:^|\/)crates\/(?:kira-core\/src\/text|kira-ui\/src\/icon\/file|kira-api\/src\/curl|kira-studio\/src\/path|kira-ade-state\/src\/board\/timeline)\.rs$/,
    },
    lib: { rs: /\btext::base_name\b/ },
  },
  {
    id: 'gpui-query-state',
    // Loading and failed reads draw through `query_state`: one title, icon, spinner delay, Retry.
    rs: {
      body: /\bSTATE_(?:LOADING_LOADING|LOAD_FAILED_TITLE)\b|\bACTION_RETRY_LABEL\b|\baction_button\(\s*"query-retry"/,
      // The drawing, the adapter that fills in its words, and the retries that repeat an action
      // rather than a read.
      notIn:
        /(?:^|\/)crates\/(?:kira-core\/src\/view\/(?:query_state|update|boot_failure)|kira-git-state\/src\/notice|kira-ui\/src\/controls\/query|kira-i18n\/.*)\.rs$/,
    },
    lib: { rs: /\bquery_state\(/ },
  },
  {
    // A read is opened by `Query::open` or `watched`, which log a key that cannot be built.
    id: 'gpui-query-open',
    rs: {
      body: /\.map\(\s*\|\w+(?::[^|]*)?\|\s*\{?\s*Query::(?:new|watched)\(/,
      notIn: /(?:^|\/)crates\/kira-query\//,
    },
    lib: { rs: /\bQuery::(?:open|watched)\(/ },
  },
  {
    // A box follows its model through `sync_value` or `Boxes`.
    id: 'gpui-value-sync',
    rs: {
      body: /\.value\(\)\s*!=[^;{]*\{[^}]{0,200}\.set_value\(/,
      notIn: /(?:^|\/)crates\/kira-ui\//,
    },
    lib: { rs: /\bsync_value\(/ },
  },
  {
    // The framed toggle row is `choice` or `framed_pick`.
    id: 'gpui-framed-pick',
    rs: {
      body: /\bToggleSize::KiraLg\b/,
      notIn: /(?:^|\/)crates\/(?:kira-ui\/|kira-core\/src\/view\/choice\.rs$)/,
    },
    lib: { rs: /\b(?:choice|framed_pick|choice_group)\(/ },
  },
  {
    // A checkbox that writes into a view is `view_checkbox`.
    id: 'gpui-view-checkbox',
    rs: {
      body: /\bform_checkbox\([^;]*?\.on_change\([^;]*?\.update\(/,
      // The gallery demo binds through `&mut App`, with no `Context` of its view.
      notIn: /(?:^|\/)crates\/kira-ui\/src\/(?:forms\/choice\.rs$|gallery\/)/,
    },
    lib: { rs: /\bview_checkbox\(/ },
  },
  {
    // A redraw each second while something runs is `each_second`.
    id: 'gpui-second-tick',
    rs: {
      body: /\bInterval::new\(\s*(?:(?:std::time::)?Duration::from_secs\(1\)|second\b)/,
      notIn: /(?:^|\/)crates\/kira-ui\//,
    },
    lib: { rs: /\beach_second\(/ },
  },
  {
    // A form's error line is `field_error`, or `error_block` without a test id.
    id: 'gpui-error-line',
    rs: {
      body: /\bdiv\(\)[^;{}]{0,40}?\.children\(\s*(?:\w+::)*error_text\(\s*\[/,
      notIn: /(?:^|\/)crates\/kira-ui\//,
    },
    lib: { rs: /\b(?:field_error|error_block)\(/ },
  },
  {
    id: 'gpui-confirm',
    // A question is built by `Question`'s constructors and asked by `ask` or `ask_view`.
    rs: {
      body: /\bQuestion\s*\{\s*(?:\w+::)*title\b|\.confirm\s*\.update\(/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/view\/confirm\.rs$/,
    },
    lib: { rs: /\bask(?:_either)?(?:_view)?\(\s*Question::/ },
  },
  {
    // The sentence saying a step cannot be undone is joined by `irreversible`.
    id: 'gpui-irreversible',
    rs: {
      body: /\bCONFIRM_IRREVERSIBLE_BODY\b/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/dialogs\/confirm\.rs$/,
    },
  },
  {
    id: 'gpui-reveal-gate',
    // A secret behind the OS gate is revealed by `reveal` or `gate`: no screen matches the answer.
    rs: {
      body: /"confirmation-required"/,
      notIn: /(?:^|\/)crates\/kira-core\//,
    },
    lib: { rs: /\breveal::(?:gate|reveal)\(|\b(?:gate|reveal)\(\s*(?:ask|this|self)\b/ },
  },
  {
    id: 'gpui-heap-release',
    // Freed heap goes back through `kira_core::heap`: it owns the `unsafe` and the platform gate.
    rs: {
      body: /\bmalloc_trim\(/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/heap\.rs$/,
    },
    lib: { rs: /\bheap::release_(?:now|freed)\(/ },
  },
  {
    id: 'gpui-config-error',
    // Which problem a form field or tab shows is `config_pane`'s.
    rs: {
      body: /\b(?:config_draft|config_form)::covers\(|\bcovers\(&\w+\.path\b/,
      notIn:
        /(?:^|\/)crates\/(?:kira-editor\/src\/config_pane\.rs$|kira-core\/src\/behaviour\/config_draft\.rs$)/,
    },
    lib: { rs: /\bconfig_pane::(?:error_at|error_for|unclaimed)\b/ },
  },
  {
    id: 'gpui-panel-popover',
    // An option list opens through `picker_popover`, which closes on a pick by itself.
    rs: {
      body: /\bpanel_popover\(/,
      notIn: /(?:^|\/)crates\/(?:kira-ui\/|kira-git\/src\/toolbar\.rs$)/,
    },
    lib: { rs: /\bpicker_popover\(/ },
  },
  {
    id: 'gpui-dialog-layer',
    // A dialog's place in the overlay stack is its `DialogHost`'s.
    rs: {
      body: /\bLayerSlot::default\(/,
      // The owner, then the overlays that are no one-model dialog host.
      notIn:
        /(?:^|\/)crates\/(?:kira-core\/|kira-shell\/src\/(?:settings|prompts)\/mod\.rs$|kira-data\/src\/objects\.rs$|kira-git\/src\/(?:view|repo_list)\.rs$|kira-ops\/src\/docker\/host\.rs$|kira-ade\/src\/plan\.rs$)/,
    },
    lib: { rs: /\b(?:DialogHost::new|follow_host)\(/ },
  },
  {
    id: 'gpui-find-option',
    // A find toggle flips through `FindOption::flip`, `FindOptions::toggle` or a `FindField`.
    rs: { body: /\bFindOption::WholeWord\s*=>/, notIn: /(?:^|\/)crates\/kira-ui\// },
    lib: { rs: /\b(?:flip|FindField::new)\(/ },
  },
  {
    id: 'gpui-column-drag',
    // A dragged column width is `ColumnSizes`'; the data grid resizes its own.
    rs: { body: /\bstruct ColumnDrag\b/, notIn: /(?:^|\/)crates\/kira-(?:ui|grid)\// },
    lib: { rs: /\bColumnSizes::new\(/ },
  },
  {
    id: 'gpui-whole-number-check',
    // A settings number is checked by `NumberField::ranged` or `range_error`.
    rs: {
      body: /\bENTER_WHOLE_NUMBER_ERROR\b/,
      notIn: /(?:^|\/)crates\/(?:kira-i18n\/|kira-shell\/src\/settings\/rows\.rs$)/,
    },
    lib: { rs: /\b(?:NumberField::ranged|range_error)\(/ },
  },
  {
    id: 'gpui-submit-chord',
    // Mod+Enter of a form is `submits`; a composer without a dialog shares its handler.
    rs: {
      body: /\.secondary\b(?!\s*\()|(?:\.secondary\(\w+\)|modifiers\.(?:platform|control)\b)[^;{}]{0,80}"enter"|"enter"[^;{}]{0,80}(?:\.secondary\(\w+\)|modifiers\.(?:platform|control)\b)/,
      notIn: /(?:^|\/)crates\/(?:kira-ui\/|kira-core\/src\/view\/(?:chord|dialog_host)\.rs$)/,
    },
    lib: { rs: /\bsubmits\(/ },
  },
  {
    id: 'gpui-table-head',
    // A head fill over hand-built cells is a table; `table` and the grid own that.
    rs: {
      body: /\.bg\(colours::BG_(?:CHROME|ELEVATED)\.hsla\(\)\)(?:(?!;\n\n)[\s\S]){0,240}?\b(?:head_)?cell(?:_at)?\b\s*[(),]/,
      notIn: /(?:^|\/)crates\/kira-ui\/src\/table\.rs$/,
    },
    lib: { rs: /\btable::table\b|\btable\(\s*"/ },
  },
  {
    id: 'gpui-table-head-fn',
    // The same table, its head cells drawn by a local `head` closure.
    rs: {
      body: /\.bg\(colours::BG_(?:CHROME|ELEVATED)\.hsla\(\)\)(?:(?!;\n\n)[\s\S]){0,240}?\bhead\(/,
      notIn: /(?:^|\/)crates\/kira-ui\/src\/table\.rs$/,
    },
    lib: { rs: /\btable::table\b|\btable\(\s*"/ },
  },
  {
    id: 'gpui-table-heads-fn',
    // A page view's head row built from the head fill and cells of its own.
    rs: {
      body: /\bcolumn_heads\(\)/,
      // Only the page views and the Docker pages: a detail panel and the gallery keep theirs.
      notIn: /^(?!.*(?:^|\/)crates\/kira-(?:data|ops)\/)/,
    },
    lib: { rs: /\blist_table\(/ },
  },
  {
    id: 'gpui-card',
    // Hairline border, radius and padding on one box is a card or a chip; `card` and `badge` own
    // those.
    rs: {
      // `.px()` of a scale value and `tokens.px("..")` are no padding.
      body: /(?<![\w.]|fn )(?:div|row|column|grow|h_flex|v_flex)\((?=(?:(?!;|(?<![\w.]|fn )(?:div|row|column|grow|h_flex|v_flex)\()[\s\S])*?\.(?:border_1\(\)|border\(px\(HAIRLINE\)\)|edge\(\)))(?=(?:(?!;|(?<![\w.]|fn )(?:div|row|column|grow|h_flex|v_flex)\()[\s\S])*?\.(?:rounded\w*|round|radius\w*)\()(?=(?:(?!;|(?<![\w.]|fn )(?:div|row|column|grow|h_flex|v_flex)\()[\s\S])*?\.(?:p[trblxy]?_\d\w*\(|p[trblxy]?\((?![)"])|pad(?:_[xy])?\())/,
      // Own `card`, `badge` and `chip`.
      notIn: /(?:^|\/)crates\/kira-ui\/src\/controls\/(?:surface|badge)\.rs$/,
    },
    lib: { rs: /\b(?:card|chip|badge)\(/ },
  },
  {
    id: 'short-sha',
    rs: {
      body: /chars\(\)\.take\(7\)|\.get\(\.\.7\)|sha\w*(?:\(\))?\[\.\.7\]|truncate\(7\)/,
      // Owns the cut.
      notIn: /(?:^|\/)crates\/kira-core\/src\/text\.rs$/,
    },
    lib: { rs: /\btext::short_sha\b/ },
  },
  {
    id: 'markdown-view',
    // Documents draw through `kira-markdown`, which lets nothing in them load or leave.
    rs: {
      body: /\bTextView::(?:markdown|html|new)\(|\btext::(?:markdown|html)\(/,
      notIn: /^apps\/kira-space-gpui\/crates\/kira-markdown\//,
    },
    lib: { rs: /\bkira_markdown::/ },
  },
  {
    id: 'natural-sort',
    go: { name: n('naturalcompare|collat') },
    ts: { name: n('naturalcompare|collat|localecompare'), body: /Intl\.Collator|localeCompare/ },
    rs: {
      name: n('naturalcompare|naturalcmp|collat'),
      body: /Collator::try_new/,
      notIn: /^apps\/kira-space-gpui\/crates\/kira-i18n\/src\/collate\.rs$/,
    },
    lib: { rs: /\bicu_collator::/ },
  },
  {
    id: 'url',
    go: { name: n('parseurl|buildurl|querystring|withquery'), body: /url\.Parse\(/ },
    ts: { name: n('parseurl|buildurl|querystring|withquery'), body: /new URL\(/ },
  },
  {
    id: 'abort',
    go: { name: n('abort|cancel') },
    ts: { name: n('abort|cancel'), body: /new AbortController/ },
  },
  {
    id: 'storage-sync',
    ts: { name: n('localstorage|persist'), body: /localStorage\./ },
    lib: { ts: /usePersistedState/ },
  },
  {
    id: 'resize-observe',
    ts: { name: n('resize|observe'), body: /new (?:Resize|Intersection)Observer/ },
    lib: { ts: /useResizeObserver|useIntersectionObserver/ },
  },
  {
    id: 'listener',
    ts: { name: n('addeventlistener'), body: /addEventListener[\s\S]*removeEventListener/ },
    lib: { ts: /useEventListener/ },
  },
  {
    id: 'yaml-edit',
    go: {
      name: n('^(?:valuenode|encodedoc|parsedoc|mapindex|removekey|setvaluekey)$'),
      body: /yaml\.NewEncoder\(/,
      notIn: /(?:^|\/)internal\/configfs\//,
    },
    rs: {
      body: /\bgranit_parser::/,
      notIn: /(?:^|\/)crates\/kira-config\/src\/yaml\//,
    },
    lib: {
      go: /configfs\.(?:EncodeYAML|ParseMapping|MapIndex|SetKey|RemoveKey|ValueNode)\(/,
      rs: /\bedit_yaml\(/,
    },
  },
  {
    // Byte ranges of a JSON file with comments: one reader and one editor of them.
    id: 'jsonc-edit',
    rs: {
      body: /\bjsonc_parser::/,
      notIn: /(?:^|\/)crates\/kira-svc-agentport\/src\/(?:jsonc|read)\.rs$/,
    },
  },
  {
    id: 'config-edit',
    go: {
      body: /ErrConflict\)\s*&&\s*attempt|\.Read\(\w+\)[\s\S]*EditYAML\([\s\S]*\.Save\(\w+,\s*hash/,
      notIn: /(?:^|\/)internal\/configfs\//,
    },
    rs: {
      // An edited text saved by hand, without the folder's check and conflict retry.
      body: /\bedit_yaml\([\s\S]*\.save\(/,
      notIn: /(?:^|\/)crates\/kira-config\/src\//,
    },
    lib: { go: /\.Edit\(\w+,/, rs: /\.edit\(/ },
  },
  {
    id: 'byte-lru',
    go: { body: /\.MoveTo(?:Back|Front)\(/, notIn: /(?:^|\/)internal\/bytelru\// },
    rs: { body: /\bLruCache\b/, notIn: /(?:^|\/)crates\/kira-base\/src\/byte_lru\.rs$/ },
    lib: { go: /bytelru\./, rs: /\bbyte_lru::|\bByteLru\b/ },
  },
  {
    id: 'process-run',
    go: { body: /procgroup\.GracefulCancel\(/, notIn: /(?:^|\/)internal\/procgroup\// },
    // A service starts no process itself; `kira-process` supervises it.
    rs: {
      body: /\bCommand::new\(|\bpre_exec\(/,
      notIn: /^(?!(?:.*\/)?crates\/kira-(?:assembly|service|svc-[^/]+)\/src\/)/,
    },
    lib: { go: /procgroup\.RunSession\(/, rs: /kira_process::/ },
  },
  {
    // The user's shell as their terminal starts it; a second spelling also probes it its own way.
    id: 'login-shell',
    rs: {
      body: /\[\s*"-l",\s*"-i"|"-l"\.into\(\),\s*"-i"|\.insert\(\s*2,\s*OsString::from\("-i"\)\)/,
      notIn: /(?:^|\/)crates\/kira-process\/src\//,
    },
    lib: { rs: /\binteractive_argv\b|\bprobe_(?:shell|env)\b/ },
  },
  {
    // Where things lie in a host's container is spelled once, beside the image that makes them.
    id: 'host-layout',
    rs: {
      body: /"\/opt\/kira\/|"\/kira\/work/,
      notIn:
        /^(?!(?:.*\/)?crates\/kira-(?:assembly|service|svc-[^/]+)\/src\/)|(?:^|\/)crates\/kira-svc-hosts\/src\/container\.rs$/,
    },
    lib: { rs: /\bcontainer::(?:WORK_DIR|runner_path|runner_home|programs_dir)\b/ },
  },
  {
    id: 'os-call',
    rs: {
      body: /\bLAContext\b|\bproc_pid_rusage\b/,
      // The one crate that holds the system calls.
      notIn: /(?:^|\/)crates\/kira-os\//,
    },
    lib: { rs: /kira_os::/ },
  },
  {
    // What opens a file type, asked of the system. The app's own crates drive their windows.
    id: 'os-file-types',
    rs: {
      body: /\bNSWorkspace\b|\bUTType\b/,
      notIn: /(?:^|\/)(?:crates\/(?:kira-os|kira-app|kira-ui)\/|vendor\/)/,
    },
    lib: { rs: /kira_os::file_types::/ },
  },
  {
    // A system file dialog the backend asks the app for; `FilesService` asks for the windows.
    id: 'backend-dialog',
    rs: {
      body: /\bDIALOG_(?:OPEN_FILE|OPEN_FILES|OPEN_DIRECTORY|SAVE_FILE)\b|\.dialog_(?:open|save)_\w+\(/,
      notIn: /(?:^|\/)(?:crates\/(?:kira-backend|kira-app|kira-wire|kira-service)\/|dialogs\.rs$)/,
    },
    lib: { rs: /\bchoose_(?:open|open_many|save|folder)\b/ },
  },
  {
    id: 'release-index',
    rs: {
      body: /kira-release-index|releases\/(?:latest\/)?download/,
      notIn: /(?:^|\/)crates\/kira-release\/src\//,
    },
    lib: { rs: /kira_release::/ },
  },
  {
    // One HTTP client in the backend, beside the two reads it serves.
    id: 'http-client',
    rs: {
      body: /\breqwest::/,
      notIn: /(?:^|\/)crates\/kira-svc-update\/src\/fetch\.rs$/,
    },
    lib: { rs: /reqwest::/ },
  },
  {
    id: 'git-output',
    // A git output format is spelled beside its parser, once.
    rs: {
      body: /"[^"\n]*(?:--porcelain|--format=%|for-each-ref|--name-status)/,
      notIn: /(?:^|\/)crates\/kira-git-porcelain\//,
    },
    lib: { rs: /kira_git_porcelain::/ },
  },
  {
    // Git starts in one crate; the password prompts beside it name git's variables too.
    id: 'git-run',
    rs: {
      body: /\bGIT_TERMINAL_PROMPT\b|\bGIT_ASKPASS\b|\bCommand::new\("git"\)/,
      // The runner link's host end serves `git upload-pack` itself; a test kit makes fixtures.
      notIn:
        /(?:^|\/)crates\/(?:kira-svc-git(?:client|cred)\/|kira-runner-client\/src\/git\.rs|[^/]+\/src\/testkit\.rs)/,
    },
    lib: { rs: /kira_svc_gitclient::/ },
  },
  {
    // One desktop side of the runner link: a second one would shake hands itself.
    id: 'runner-client',
    rs: {
      body: /\bclient_handshake\(/,
      notIn: /(?:^|\/)crates\/kira-runner-(?:client|testkit|proto)\//,
    },
    lib: { rs: /kira_runner_client::/ },
  },
  {
    id: 'pty-master',
    go: { body: /pty\.Setsize\(/ },
    rs: { body: /\bpty_process::/, notIn: /(?:^|\/)crates\/kira-process\/src\/pty\.rs$/ },
  },
  {
    // A pattern that matches escape sequences: output as plain text has one owner.
    id: 'escape-strip',
    rs: {
      body: /"\^?\\(?:x1[bB]|u\{0*1[bB]\})\\\[/,
      notIn: /(?:^|\/)crates\/kira-process\/src\/text\.rs$/,
    },
  },
  {
    // An agent CLI named as a program: the providers own how one is found and run.
    id: 'agent-cli',
    rs: {
      body: /(?:\b(?:Command::new|PathLocator::new|arg|locate|which)\(\s*&?|\b(?:argv|args)\s*(?:=\s*)?(?:vec!)?\s*\[\s*)(?:OsString::from\()?"(?:claude|opencode)"/,
      notIn: /(?:^|\/)crates\/kira-svc-agents\/|(?:^|\/)tests(?:\.rs$|\/)/,
    },
    lib: { rs: /\bkira_svc_agents::/ },
  },
  {
    id: 'sandbox-denies',
    go: {
      body: /"(?:Edit|Bash)\([^"]*"\s*\+|filepath\.Base\(\w+\) == "bin"/,
    },
    rs: {
      body: /format!\(\s*"(?:Edit|Read)\(\/|file_name\(\)[^;{}]*==\s*"bin"/,
      notIn: /(?:^|\/)crates\/kira-svc-agents\/src\/sandbox\.rs$/,
    },
    lib: {
      rs: /\bsandbox::(?:sandbox_denies|install_prefix)\(/,
    },
  },
  {
    id: 'owner-sandbox',
    go: { body: /agentsandbox\.Input\{/ },
    rs: {
      // A launch policy put together, or a tunnel served, outside the sandbox crate.
      body: /\bPolicyInput\s*\{|\bMethod::CONNECT\b/,
      notIn: /(?:^|\/)crates\/kira-svc-sandbox\/src\//,
    },
    lib: { rs: /\bowner::owner_policy\(/ },
  },
  {
    id: 'outbound-proxy',
    rs: {
      // Reading the proxy variables or shaking hands with a proxy outside the crate that owns it.
      body: /\bMatcher::builder\(|\bSocksV5::new\b|\bTunnel::new\(/,
      notIn: /(?:^|\/)crates\/kira-proxy\/src\//,
    },
    lib: { rs: /\bkira_proxy::/ },
  },
  {
    id: 'mcp-http',
    go: {
      body: /mcp\.NewStreamableHTTPHandler\(|auth\.RequireBearerToken\(/,
      notIn: /(?:^|\/)internal\/mcphttp\//,
    },
    rs: {
      body: /\bStreamableHttpService::new\b/,
      notIn: /(?:^|\/)crates\/kira-svc-agentmcp\/src\/http\.rs$/,
    },
    lib: { go: /mcphttp\./, rs: /\bkira_svc_agentmcp::http::/ },
  },
  {
    id: 'hook-endpoint',
    go: {
      body: /Header\.Get\("X-Kira-Terminal"\)/,
    },
    rs: {
      // Reading the terminal header: one Rust module checks a hook request, for every endpoint.
      body: /\.get\(\s*(?:(?:HeaderName::from_static\(\s*)?TERMINAL_HEADER\b|"x-kira-terminal")|header\(TERMINAL_HEADER\)\.filter/,
      notIn: /(?:^|\/)crates\/kira-local-http\/src\/hook\.rs$/,
    },
    lib: { rs: /\bkira_local_http::hook::/ },
  },
  {
    id: 'frame-prefix',
    go: {
      body: /binary\.(?:PutUvarint|AppendUvarint|ReadUvarint)\(/,
      // The journal frames its own checksummed records on disk; the sidecar codec writes the frame
      // id inside a body `lenframe` delimits.
      notIn:
        /(?:^|\/)internal\/(?:lenframe|runner\/journal)\/|(?:^|\/)internal\/sidecar\/frame\.go$/,
    },
    rs: {
      name: n('uvarint'),
      // The shift by seven bits of a varint's next byte.
      body: />>=\s*7\b|<<\s*\(\s*7\s*\*/,
      notIn: /(?:^|\/)crates\/kira-base\/src\/uvarint\.rs$/,
    },
    lib: { go: /lenframe\./, rs: /\buvarint::/ },
  },
  {
    id: 'clock',
    rs: {
      body: /Timestamp::now|SystemTime::now|Zoned::now|TimeZone::system/,
      // Own the time and zone of the GPUI app and of the Rust backend.
      notIn: /(?:^|\/)crates\/kira-(?:core|base)\/src\/clock\.rs$/,
    },
    lib: { rs: /\bClock::(?:now|zone|locale)|kira_base::clock|\.clock\(\)\.(?:now|instant)/ },
  },
  {
    id: 'sqlite-open',
    rs: {
      body: /\bConnection::open\w*\(/,
      // Owns every database file of the Rust backend: pragmas, mode, steps.
      notIn: /(?:^|\/)crates\/kira-svc-store\/src\//,
    },
    lib: { rs: /\bDb::open\(|\btestkit::fresh\(/ },
  },
  {
    id: 'cipher',
    rs: {
      body: /\bAes256Gcm\b|\bsecurity_framework\b/,
      // Owns the one key and cipher of the Rust backend.
      notIn: /(?:^|\/)crates\/kira-svc-secrets\/src\//,
    },
    lib: { rs: /\bkira_svc_secrets::/ },
  },
  {
    id: 'sql-text',
    rs: {
      // A statement written at its call, outside a crate's `sql.rs`.
      body: /\.(?:prepare|prepare_cached|execute|execute_batch|query_row)\(\s*r?#*"/,
      notIn:
        /^(?!(?:.*\/)?crates\/kira-(?:assembly|service|svc-[^/]+)\/src\/)|(?:^|\/)crates\/kira-svc-store\/src\/|\/sql\.rs$/,
    },
  },
  {
    id: 'tooltip-body',
    ts: {
      body: /<TooltipContent\b[^>]*>\s*<(?:div|dl|KeyValueList)\b/,
      notIn: /(?:^|\/)packages\/theme\/src\/components\//,
    },
    lib: { ts: /TooltipDetails/ },
  },
  {
    id: 'gpui-tool-button',
    rs: {
      body: /^(?=[\s\S]*\bButtonVariant::Toolbar\b)(?=[\s\S]*\bButtonSize::KiraIcon\b)/,
      notIn: /(?:^|\/)crates\/kira-ui\//,
    },
    lib: { rs: /(?<!fn )\btool_button\(/ },
  },
  {
    id: 'gpui-split-button',
    rs: {
      body: /\.size\(ButtonSize::KiraIcon\)\s*\.icon\("chevron-down"\)/,
      notIn: /(?:^|\/)crates\/kira-ui\//,
    },
    lib: { rs: /(?<!fn )\bsplit_button\(/ },
  },
  {
    id: 'gpui-svg-text',
    rs: {
      body: /"<(?:svg|text)[\s>]/,
      notIn:
        /(?:^|\/)crates\/(?:kira-markdown\/|kira-ui\/build\.rs$|kira-data\/src\/proof\/shot\/canvas\.rs$)/,
    },
    lib: { rs: /\bCanvas::new\(/ },
  },
  {
    id: 'gpui-bar',
    rs: {
      body: /\.h\(px\(\s*(?:\w+::)*lengths::(?:BAR_H|TABBAR_H)\b|\.tall\(Height::(?:Bar|TabBar)\)/,
      notIn: /(?:^|\/)crates\/kira-ui\//,
    },
    lib: { rs: /(?<!fn )\btoolbar\(\)/ },
  },
  {
    // A helper that only returns a quiet line of text: `muted`, `hint` or `note`.
    id: 'gpui-quiet-text',
    rs: {
      body: /^(?![\s\S]*(?<![\w.])(?:div|row|column|grow|h_flex|v_flex)\([\s\S]*(?<![\w.])(?:div|row|column|grow|h_flex|v_flex)\()[^{]*\{\s*(?:mark\([^;{]*,\s*)?(?:div|row|column|grow|h_flex|v_flex)\((?:\w+::\w+)?\)(?=[^;]*\.text_color\((?:\w+::)*colours::FG_(?:MUTED|SUBTLE)\b)(?=[^;]*\.child\(text\()[^;]*\}\s*$/,
      notIn: /(?:^|\/)crates\/kira-ui\//,
    },
    lib: { rs: /(?<!fn )\b(?:muted|muted_sm|hint|note|toned|data_text)\(/ },
  },
  {
    // A helper that only cuts one line of text: `clipped`.
    id: 'gpui-clipped-text',
    rs: {
      body: /^(?![\s\S]*(?<![\w.])(?:div|row|column|grow|h_flex|v_flex)\([\s\S]*(?<![\w.])(?:div|row|column|grow|h_flex|v_flex)\()[^{]*\{\s*(?:mark\([^;{]*,\s*)?(?:div|row|column|grow|h_flex|v_flex)\((?:\w+::\w+)?\)(?=[^;]*\.truncate(?:d\(Truncate::End\)|\(\)))(?=[^;]*\.child\(text\()[^;]*\}\s*$/,
      notIn: /(?:^|\/)crates\/kira-ui\//,
    },
    lib: { rs: /(?<!fn )\bclipped\(/ },
  },
  {
    // A menu or popover placed at the pointer: a key press leaves it anywhere.
    id: 'gpui-pointer-anchor',
    rs: {
      body: /\bwindow\.mouse_position\(\)/,
      // `kira-ui` owns hover and drag tracking; a drag follows the pointer by nature.
      notIn: /(?:^|\/)crates\/(?:kira-ui\/|kira-ade\/src\/plan\/drag\.rs$)/,
    },
  },
  {
    id: 'gpui-error-alert',
    rs: {
      body: /\balert\(\s*(?:\w+::)*AlertVariant::Error\)/,
      notIn: /(?:^|\/)crates\/kira-ui\//,
    },
  },
  {
    // A unit that spawns and clears a flag keeps a write's pending state by hand: `AsyncAction`.
    id: 'gpui-hand-pending',
    rs: {
      body: /^(?=[\s\S]*\bspawn(?:_in)?\()(?=[\s\S]*\.(?:pending|busy|saving|removing|sending|loading|starting|opening|fetching|updating|copying|resuming|writing|retrying|running)\s*=\s*false\b)/,
      notIn:
        /(?:^|\/)crates\/(?:kira-core\/src\/(?:behaviour\/action|dialogs\/confirm)|kira-query\/src\/hydrate)/,
    },
  },
  {
    // A copy said by hand: `announce::copy`.
    id: 'gpui-copy-announce',
    rs: {
      body: /\bwrite_to_clipboard\([\s\S]*?(?<!fn )\bannounce\(/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/announce/,
    },
    lib: { rs: /\bannounce::copy\(/ },
  },
  {
    // An error with no engine code is `EngineError::local`.
    id: 'gpui-engine-error',
    rs: {
      body: /EngineError\s*\{\s*code:\s*String::new\(\)/,
      notIn: /(?:^|\/)crates\/kira-studio\/src\/engine\.rs$/,
    },
    lib: { rs: /\bEngineError::local\(/ },
  },
  {
    // A "Copied" mark timed by hand: `copy_button` or `Copied::keyed`.
    id: 'gpui-copy-state',
    rs: {
      body: /\bclear_copied\b|\bcopied\s*=\s*true\b/,
      notIn: /(?:^|\/)crates\/kira-ui\//,
    },
    lib: { rs: /\bCopied::keyed\(|(?<!fn )\bcopy_button\(/ },
  },
  {
    // A copy button with words of its own is `worded_copy_button`.
    id: 'gpui-worded-copy',
    rs: {
      body: /\bCopied::keyed\(/,
      // `send_bar` takes its text from a later call.
      notIn:
        /(?:^|\/)crates\/(?:kira-ui\/|kira-core\/src\/view\/copy\.rs$|kira-review-window\/src\/review\/send_bar\.rs$)/,
    },
    lib: { rs: /\bworded_copy_button\(/ },
  },
  {
    // Trimmed, non-empty parts of typed text are `filled`.
    id: 'gpui-trimmed-parts',
    rs: {
      body: /\.map\(str::trim\)\s*\.filter\([^)]*is_empty\(\)\)\s*\.map\(str::to_owned\)/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/text\.rs$/,
    },
    lib: { rs: /\bfilled\(/ },
  },
  {
    // A chip that names its kind is `value_chip` or `named_value_chip`.
    id: 'gpui-value-chip',
    rs: { body: /\.attr\(\s*"chip"/, notIn: /(?:^|\/)crates\/kira-ui\// },
    lib: { rs: /\b(?:named_)?value_chip\(/ },
  },
  {
    // An editor's family is `face`, which picks Monaco's own or the data font.
    id: 'gpui-editor-face',
    rs: {
      body: /\bcode_font\(\)/,
      notIn: /(?:^|\/)crates\/(?:kira-ui\/src\/style\.rs|kira-editor\/src\/view\.rs)$/,
    },
    lib: { rs: /\bface\(/ },
  },
  {
    // A terminal's start grid typed by hand: `START_SIZE`;
    // an agent's terminal: `open_agent_terminal`.
    id: 'gpui-start-size',
    rs: {
      body: /\bcols:\s*80\b|\(80,\s*24\)|\bconst (?:COLS|ROWS)\b/,
      notIn: /(?:^|\/)crates\/(?:kira-core\/src\/terminals|kira-terminal)\//,
    },
    lib: { rs: /\bSTART_SIZE\b|(?<!fn )\bopen_agent_terminal\(/ },
  },
  {
    // A single-pick `toggle_group` hands out an empty list for a press on the chosen item.
    id: 'gpui-single-pick',
    rs: {
      body: /(?<![.\w]|fn )toggle_group\((?![\s\S]*\.multiple\()/,
      notIn: /(?:^|\/)crates\/kira-ui\//,
    },
    lib: { rs: /(?<!fn )\bsingle_pick\(/ },
  },
  {
    // Screens are read per site by the `hand-press` kind of gpuiBlocks.ts.
    id: 'gpui-hand-press',
    rs: {
      body: /\.on_click\(/,
      notIn: /^(?!.*crates\/kira-(?:editor|graph|grid|markdown|terminal)\/)/,
    },
  },
  {
    // `tabs` and `tab_strip` own the tab list, and the close and middle press of a tab.
    id: 'gpui-hand-tabs',
    rs: {
      body: /\bRole::TabList\b|^(?=[\s\S]*(?:MouseButton::Middle|\bis_middle_click\b))(?=[\s\S]*(?:\bicon\(\s*"close"|_button\([^;]*"close"))/,
      notIn: /(?:^|\/)crates\/kira-ui\/src\/panel\//,
    },
    lib: { rs: /\b(?:tabs|tab_strip)\(/ },
  },
  {
    id: 'gpui-list-keys',
    // `NavRow` only, not `navigate(`: git review has an unrelated one.
    rs: { body: /\bNavRow\b/, notIn: /(?:^|\/)crates\/kira-ui\// },
  },
  {
    // A list walked by matching key names, in a function that reads a key. The grid, the terminal
    // and the editor read keys of their own.
    id: 'gpui-list-key-arms',
    rs: {
      body: /^(?=[\s\S]*(?:\bkeystroke\b|\.key\b))(?=[\s\S]*"(?:up|down|home|end|pageup|pagedown)")/,
      notIn:
        /(?:^|\/)crates\/kira-(?:ui|grid|terminal|editor|testhost)\/|(?:^|\/)apps\/kira-space-gpui\/harness\//,
    },
    lib: { rs: /\bvirtual_list\(/ },
  },
  {
    // A dialog built under `framed`, which adds what every window dialog needs.
    id: 'gpui-raw-dialog',
    rs: {
      body: /(?<![\w.]|fn )dialog\(/,
      notIn: /(?:^|\/)crates\/(?:kira-ui\/|kira-core\/src\/view\/dialog_host\.rs$)/,
    },
    lib: { rs: /\bframed\(/ },
  },
  {
    // A window root built without the app's line height.
    id: 'gpui-window-root',
    rs: {
      body: /\bRoot::new\(/,
      notIn: /(?:^|\/)(?:crates\/kira-ui|harness)\/|_tests\.rs$/,
    },
    lib: { rs: /\bwindow_root\(/ },
  },
  {
    id: 'gpui-raw-control',
    rs: {
      body: /\b(?:Input|Textarea|Select|DatePicker)::new\(/,
      notIn: /(?:^|\/)crates\/kira-(?:ui|editor)\//,
    },
    lib: { rs: /(?<!fn )\b(?:form_input|form_textarea|form_select|search_field|secret_input)\(/ },
  },
  {
    // A second strict decoder. `kira-studio`'s tree path keeps a malformed escape as written.
    id: 'gpui-percent-decode',
    rs: {
      body: /[!=]=\s*b'%'|\bb'%'\s*=>/,
      notIn: /(?:^|\/)crates\/(?:kira-core\/src\/percent|kira-studio\/src\/path)\.rs$/,
    },
    lib: { rs: /\bdecode_strict\(/ },
  },
  {
    // A local calendar date formatted by hand.
    id: 'gpui-local-date',
    rs: {
      body: /\bClock::zone\(cx\)\.to_datetime\([^;]*\.date\(\)/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/clock\.rs$/,
    },
  },
  {
    // A payload value turned into cell text by hand.
    id: 'gpui-json-cell',
    rs: {
      body: /Value::String\((\w+)\) => Some\(\1\.clone\(\)\),\s*(\w+) => Some\(\2\.to_string\(\)\)/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/approvals\.rs$/,
    },
  },
  {
    // A previewed prompt joined by hand, in a screen or a backend crate.
    id: 'gpui-prompt-preview',
    rs: {
      body: /if \w+\.var\.is_empty\(\) \{\s*(?:\w+\.text\.as_str\(\)|&\w+\.text\b)/,
      notIn: /(?:^|\/)crates\/kira-wire\/src\/preview\.rs$/,
    },
  },
  {
    // Secret values replaced in text by hand.
    id: 'run-mask',
    rs: {
      name: n('mask_values|run_mask|secret_mask'),
      body: /^(?=[\s\S]*\bAhoCorasick\b)(?=[\s\S]*\.replace_all)/,
      notIn: /(?:^|\/)crates\/kira-base\/src\/mask\.rs$/,
    },
  },
  {
    // How a run ended, worded by hand.
    id: 'run-outcome',
    rs: {
      body: /"stopped by you"|"its window closed while it ran"/,
      notIn: /(?:^|\/)crates\/kira-svc-agents\/src\/outcome\.rs$/,
    },
  },
  {
    // Offers kept whole or ranked, chosen by hand.
    id: 'gpui-suggest-narrow',
    rs: {
      body: /else \{\s*(?:\w+::)*rank\(\w+, /,
      notIn: /(?:^|\/)crates\/kira-ui\/src\/forms\/suggest\.rs$/,
    },
  },
  {
    // An object's dotted name built from its path by hand.
    id: 'gpui-qualified-name',
    rs: {
      body: /\.split\('\/'\)[\s\S]{0,300}?\.join\("\."\)/,
      notIn: /(?:^|\/)crates\/kira-studio\/src\/path\.rs$/,
    },
  },
  {
    // A window's lazily made entity kept in a hand-written slot.
    id: 'gpui-window-slot',
    rs: {
      body: /slot\.update\(cx, \|slot, _\| slot\.0 = Some\(/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/per_window\.rs$/,
    },
  },
  {
    // A request's stop or its key and value table spec written by hand.
    id: 'gpui-request-flight',
    rs: {
      body: /kira_studio::data::cancel\([\s\S]{0,200}?\.task = None|enabled_name: say\(studio::KEY_VALUE_ENABLED_ARIA\)/,
      notIn: /(?:^|\/)crates\/kira-api\/src\/request\/run\.rs$/,
    },
  },
  {
    // An app-wide store's first use written by hand.
    id: 'gpui-shared-store',
    rs: {
      body: /\bShared(?:::<[^>]*>)?::try_get\(cx\)[\s\S]{0,300}?\bShared(?:::<[^>]*>)?::install\(/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/stores\.rs$/,
    },
  },
  {
    // A file or folder dialog asked by hand. The app's host answers the backend with GPUI's own.
    id: 'gpui-file-dialog',
    rs: {
      body: /\bprompt_for_paths\b|\bFILES_SERVICE_CHOOSE_/,
      notIn:
        /(?:^|\/)crates\/(?:kira-core\/src\/folder\.rs$|kira-app\/src\/host\.rs$|kira-backend\/tests\/)/,
    },
  },
  {
    // A second encoder. curl's lower-case hex is its own rule.
    id: 'gpui-percent-encode',
    rs: {
      // A loop over bytes: escaping chosen characters only is another job. Then Go's query
      // escape by hand.
      body: /\.bytes\(\)[\s\S]*"%\{\w*:02X\}|\.replace\((?:' '|"%20"), "\+"\)/,
      notIn: /(?:^|\/)crates\/kira-base\/src\/percent\.rs$/,
    },
  },
  {
    // A module's chord hold, which is taken once while shown and dropped when not.
    id: 'gpui-module-chords',
    rs: {
      body: /\bchords\.is_empty\(\)/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/commands\.rs$/,
    },
  },
  {
    // A view that takes Tab from the window root by hand. `claim_tab` binds it once per app.
    id: 'gpui-tab-claim',
    rs: {
      body: /\bKeyBinding::new\(\s*"(?:shift-)?tab",\s*NoAction\b/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/shortcuts\/mod\.rs$/,
    },
  },
  {
    // A terminal taken by a hand-built entry. `TerminalStore::claim` builds it.
    id: 'gpui-terminal-claim',
    rs: {
      body: /\bstore\.adopt\(/,
      notIn: /(?:^|\/)crates\/(?:kira-core|kira-testhost)\//,
    },
  },
  {
    // An inline edit built by hand, with its own weak view and focus.
    id: 'gpui-inline-edit',
    rs: {
      body: /\bInlineEdit::new\(/,
      notIn: /(?:^|\/)crates\/(?:kira-core\/src\/view\/inline_edit\.rs$|kira-ui\/)/,
    },
    lib: { rs: /\b(?:inline|applied)_edit\(/ },
  },
  {
    // A refused save's Refresh and Overwrite wired by hand. The review file view saves over a
    // changed file from its own banner, a different case.
    id: 'gpui-save-failure',
    rs: {
      body: /\.conflict\((?!\))/,
      notIn:
        /(?:^|\/)crates\/(?:kira-core\/src\/view\/save_failure\.rs$|kira-review\/src\/file_view\.rs$|kira-ui\/)/,
    },
    lib: { rs: /\bsave_failure\(/ },
  },
  {
    // Hiding or removing a repository by hand: both also close its workspace and update
    // `CodeRepos`.
    id: 'gpui-repo-removal',
    rs: {
      body: /\bCODE_WORKSPACE_SERVICE_(?:SET_REPO_HIDDEN|REMOVE_REPO)\b/,
      notIn: /(?:^|\/)crates\/(?:kira-core\/src\/repos\.rs$|kira-wire\/|kira-testhost\/)/,
    },
  },
  {
    // State kept by window id outlives its window. `PerWindow` drops it on close.
    id: 'gpui-per-window',
    rs: {
      body: /Map<\s*(?:gpui::)?WindowId\b/,
      notIn: /(?:^|\/)crates\/kira-core\/src\/view\/overlays\.rs$/,
    },
  },
  {
    // A data view's Refresh, Stop or count button built by hand: the tooltip shortcut and the red
    // tone drift.
    id: 'gpui-data-read-buttons',
    rs: {
      body: /tool_button\(\s*"[\w-]+",\s*(?:"debug-stop"|"symbol-number"|"refresh",[\s\S]{0,200}?ShortcutId::ViewRefresh)/,
      notIn: /^(?!.*crates\/kira-data\/)|crates\/kira-data\/src\/paged\.rs$/,
    },
  },
  {
    // A second filter history button, clear button or saved-list write.
    id: 'gpui-saved-queries',
    rs: {
      body: /\bQUERIES_SERVICE_(?:DELETE|TOUCH)\b|"filter-history-button"[\s\S]{0,80}?tool_button/,
      notIn: /^(?!.*crates\/kira-data\/)|crates\/kira-data\/src\/(?:saved_row|filter_history)\.rs$/,
    },
  },
  {
    // A menu item edited in place, or a menu opened past `open_menu`.
    id: 'gpui-menu-item',
    rs: {
      body: /if let MenuItem::Item \{[^}]*\}\s*=\s*&mut|\bmenu\.open_at\(/,
      notIn: /(?:^|\/)crates\/kira-core\//,
    },
  },
  {
    // A menu entry is built by `Entry::new` or `plain` and its setters, never by struct update.
    id: 'gpui-menu-entry',
    rs: {
      body: /\.\.(?:\w+::)*Entry::(?:default|new|plain)\(/,
      notIn: /(?:^|\/)crates\/(?:kira-core\/src\/dialogs\/context_menu|kira-app\/src\/window)\.rs$/,
    },
  },
  {
    // A walk of the commit graph read by hand: the shared store copy and the credit loop.
    id: 'gpui-commit-walk',
    rs: {
      body: /\bcredit_message\(/,
      notIn: /(?:^|\/)crates\/kira-git-state\/src\/(?:walk_reader|graph_stream)\.rs$/,
    },
  },
  {
    // A mutation sent past the seam reaches no other tab on what it wrote.
    id: 'gpui-committed-write',
    rs: {
      body: /\bdata::mutate\(/,
      notIn: /(?:^|\/)crates\/kira-studio\/src\/committed\.rs$/,
    },
  },
  {
    // A `data:` operation sent by hand. The engine lookup, decode and error texts live in
    // `data.rs`.
    id: 'gpui-data-request',
    rs: {
      body: /\.request\(\s*"data:/,
      notIn: /(?:^|\/)crates\/(?:kira-studio\/src\/(?:data|engine)\.rs$|kira-testhost\/)/,
    },
  },
  {
    // Find toggles turned into a pattern by hand. `kira-git-state` matches commit fields by rules
    // of
    // its own.
    id: 'gpui-search-pattern',
    rs: {
      body: /\bRegexBuilder::new\(/,
      notIn:
        /(?:^|\/)crates\/(?:kira-core\/src\/search_pattern\.rs$|kira-file-search\/src\/pattern\.rs$|kira-git-state\/)/,
    },
    lib: { rs: /\bsearch_pattern\(/ },
  },
  {
    // `gh` or `az` located outside the crate that owns the code hosts.
    id: 'code-host-cli',
    rs: {
      body: /\b(?:homebrew_paths|PathLocator::new)\(\s*"(?:gh|az)"/,
      notIn: /(?:^|\/)crates\/kira-svc-githost\//,
    },
    lib: { rs: /\bkira_svc_githost::/ },
  },
  {
    // A column grip by hand. The one of `resize_grip` takes arrow keys and shows its focus.
    id: 'gpui-hand-grip',
    rs: {
      body: /\.cursor_col_resize\(\)/,
      notIn: /(?:^|\/)crates\/kira-(?:ui|grid)\//,
    },
    lib: { rs: /\bresize_grip\(/ },
  },
  {
    // A write's pending mark kept by hand beside its spawn. `AsyncAction` holds both.
    id: 'gpui-hand-mark',
    rs: {
      body: /^(?=[\s\S]*\bspawn(?:_in)?\()[\s\S]*?\.\w*(?:pending|busy|saving|sending|submitting|reviewing|reading|taking)\w*(?:\s*=\s*true\b|\.insert\()/,
      // Held to the ADE crate only: the other crates still keep their marks by hand.
      notIn: /^(?!.*crates\/kira-ade\/)/,
    },
  },
  {
    // What a failed call says, and which code it carried.
    id: 'gpui-call-error',
    rs: {
      name: /^error_text$/,
      body: /matches!\([^;{]*CallError::Remote|CallError::Remote\(\w+\)\s*=>\s*\w+\.message|fn error_text\(\w+: &(?:\w+::)*CallError\)/,
      notIn: /(?:^|\/)crates\/(?:kira-query\/src\/error|kira-ui\/src\/forms\/input)\.rs$/,
    },
  },
  {
    // A settings write outside the store skips its queue and can overtake a patch.
    id: 'gpui-settings-write',
    rs: {
      body: /\bSETTINGS_SERVICE_SET\b/,
      // The backend service crates register the method; only the screen side writes through it.
      notIn: /(?:^|\/)crates\/(?:kira-core\/src\/settings\.rs$|kira-svc-[a-z-]+\/)/,
    },
    lib: { rs: /\bSettingsStore::(?:send|patch)\(/ },
  },
  {
    id: 'gpui-row-menu',
    rs: {
      body: /"f10"|on_mouse_down\(\s*(?:\w+::)*MouseButton::Right\b/,
      // The terminal, grid and graph canvases hit-test their own menus.
      notIn: /(?:^|\/)crates\/kira-(?:ui|terminal|grid|graph)\//,
    },
  },
  {
    // A context menu is the window's: its host holds the layer and returns the focus.
    id: 'gpui-direct-menu',
    rs: {
      body: /(?<![\w.]|fn )context_menu\(/,
      notIn: /(?:^|\/)crates\/(?:kira-ui\/|kira-core\/src\/view\/menu\.rs$)/,
    },
    lib: { rs: /\bopen(?:_named)?_menu\(/ },
  },
  {
    id: 'agent-text-template',
    // The template library runs only behind the crate that closes where it differs from Go.
    rs: { body: /\bgotmpl::/, notIn: /(?:^|\/)crates\/kira-agent-texts\// },
  },
  {
    id: 'cron',
    // One caller of the cron library: it holds the rules that match the Go app's grammar.
    rs: { body: /\bcroner::/, notIn: /(?:^|\/)crates\/kira-svc-scripts\/src\/cron\.rs$/ },
  },
];

const GO_FUNC = /^func\s+(?:\(\s*\w*\s*\*?\s*[\w.[\], ]+\)\s*)?(\w+)/;
const TS_FUNC = /^(?:export\s+)?(?:default\s+)?(?:async\s+)?function\*?\s+(\w+)/;
const TS_CONST =
  /^(?:export\s+)?const\s+(\w+)(?:\s*:[^=]+)?\s*=\s*(?:async\s*)?(?:\(|function\b|\w+\s*=>)/;
const RS_FUNC =
  /^(\s*)(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?(?:extern\s+"C"\s+)?fn\s+(\w+)/;
// Braced only: `mod tests;` keeps its code in another file.
const RS_TEST_MOD = /^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{/;
const CLOSERS = /^(?:\}|\)|\]);?\)?;?\s*$|^\}\)\);?\s*$/;

/** End line (1-based) of the unit at 0-based `from`: next column-0 closer, or the line itself. */
function unitEnd(lines: readonly string[], from: number, braceLang: boolean): number {
  const first = lines[from];
  if (!braceLang && /;\s*$/.test(first) && !/[({[]\s*$/.test(first)) return from + 1;
  for (let i = from + 1; i < lines.length; i++) {
    if (CLOSERS.test(lines[i])) return i + 1;
    if (
      i > from + 1 &&
      (GO_FUNC.test(lines[i]) || TS_FUNC.test(lines[i]) || TS_CONST.test(lines[i]))
    ) {
      return i;
    }
  }
  return lines.length;
}

/** Index of the `#[cfg(test)]` module that ends a Rust file, else the line count. */
function rustTestsFrom(lines: readonly string[]): number {
  const at = lines.findIndex(
    (l, i) => l.trim() === '#[cfg(test)]' && RS_TEST_MOD.test(lines[i + 1] ?? ''),
  );
  return at < 0 ? lines.length : at;
}

/** Rust functions and methods, each ending at the brace of its own indentation. */
function rustUnits(file: string, lines: readonly string[]): Unit[] {
  const out: Unit[] = [];
  const stop = rustTestsFrom(lines);
  for (let i = 0; i < stop; i++) {
    const m = RS_FUNC.exec(lines[i]);
    if (!m) continue;
    let end = i + 1;
    // A signature ending in `;` (trait method) and a one-line body are the whole unit.
    if (!/[;}]\s*$/.test(lines[i])) {
      while (end < stop && lines[end] !== `${m[1]}}`) end++;
      end++;
    }
    out.push({
      name: m[2],
      file,
      start: i + 1,
      end,
      lang: 'rs',
      body: lines.slice(i, end).join('\n'),
    });
  }
  return out;
}

/** Line-based unit extractor for Go, Rust, TS/JS and Vue (one component unit per SFC). */
export function extractUnits(file: string, text: string): Unit[] {
  const lines = text.split('\n');
  if (file.endsWith('.vue')) {
    const base = file.slice(file.lastIndexOf('/') + 1).replace(/\.vue$/, '');
    return [{ name: base, file, start: 1, end: lines.length, lang: 'ts', body: text }];
  }
  if (file.endsWith('.rs')) return rustUnits(file, lines);
  const go = file.endsWith('.go');
  const out: Unit[] = [];
  lines.forEach((line, i) => {
    const m = go ? GO_FUNC.exec(line) : (TS_FUNC.exec(line) ?? TS_CONST.exec(line));
    if (!m) return;
    const end = unitEnd(lines, i, go || /\{\s*$/.test(line));
    out.push({
      name: m[1],
      file,
      start: i + 1,
      end,
      lang: go ? 'go' : 'ts',
      body: lines.slice(i, end).join('\n'),
    });
  });
  return out;
}

export interface FamilyMatch {
  family: string;
  unit: Unit;
  handRolled: boolean;
}

/** One unit per file of `units`, for the rules that read a file as a whole. */
function wholeFiles(units: readonly Unit[]): Unit[] {
  const byFile = new Map<string, Unit>();
  for (const u of units) {
    const file = byFile.get(u.file);
    if (file) file.body += `\n${u.body}`;
    else byFile.set(u.file, { ...u, name: u.file, start: 1 });
  }
  return [...byFile.values()];
}

export function matchFamilies(units: readonly Unit[]): FamilyMatch[] {
  const out: FamilyMatch[] = [];
  const files = wholeFiles(units).map((unit) => ({ unit, whole: true }));
  for (const { unit, whole } of [...units.map((unit) => ({ unit, whole: false })), ...files]) {
    for (const f of FAMILIES) {
      const rule = f[unit.lang];
      if (!rule || (rule.wholeFile ?? false) !== whole) continue;
      if (rule.notIn?.test(unit.file) ?? false) continue;
      if (!(rule.name?.test(unit.name) || rule.body?.test(unit.body))) continue;
      const lib = f.lib?.[unit.lang];
      out.push({ family: f.id, unit, handRolled: !(lib?.test(unit.body) ?? false) });
    }
  }
  return out;
}
