#!/bin/sh
# One UI language. Named exemptions (PERMANENT below) cover a real requirement a primitive cannot
# meet. U39-U63 never scan `/behaviour/` (the owning modules) or `/testing/`. The token layer
# rules at the end have no exemptions.
set -e

cd "$(dirname "$0")/.."

export LC_ALL=C

GNU_GREP=""
for candidate in ggrep grep; do
  if command -v "$candidate" >/dev/null 2>&1 && echo x | "$candidate" -qP 'x' 2>/dev/null; then
    GNU_GREP=$candidate
    break
  fi
done
if [ -z "$GNU_GREP" ]; then
  echo "check-ui-primitives: GNU grep with -P is required (macOS: brew install grep, provides ggrep)." >&2
  exit 1
fi

DIRS="apps/kira-space/frontend/src apps/kira-space/frontend/mobile packages/workbench/src packages/theme/src"
CORE_DIRS="packages/git-ipc/src"
# A missing scan root scans nothing, which passes every rule.
for root in $DIRS $CORE_DIRS; do
  [ -d "$root" ] || { echo "check-ui-primitives: scan root $root is missing" >&2; exit 1; }
done

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

cat >"$TMP/perm" <<'PERMANENT'
# foundation
U41 packages/workbench/src/terminal/terminalRenderer.ts # xterm engine host maps Shift+Enter to meta-Enter bytes, not an app shortcut
U62 packages/workbench/src/terminal/terminalRenderer.ts # xterm engine host owns terminal focus: Terminal.focus(), not DOM focus
U36 packages/theme/src/components/VarText.vue # inline variable mark, not a content box
U36 apps/kira-space/frontend/src/ade/v2/details/AdeStepRail.vue # substep tile: state border (dashed, error) and fill a Card cannot draw
U36 packages/workbench/src/approvals/ApprovalBox.vue # outlined focus box: Card draws no border, and each section reads as its own frame
# apps/kira-space
U101 apps/kira-space/frontend/mobile/TabBar.vue # count badge marks pending approvals, not a tab count
U101 apps/kira-space/frontend/mobile/components/PhoneApprovals.vue # count marks agent requests awaiting the person
U221 apps/kira-space/frontend/mobile/screens/TaskScreen.vue # the needs row's headline, amber by design, not an error message
U221 apps/kira-space/frontend/mobile/components/PhoneKiraAsks.vue # the ask row's headline, amber by design, not an error message
U221 apps/kira-space/frontend/mobile/components/PhonePlanBand.vue # the overdue count in a day head, not a message
U221 apps/kira-space/frontend/mobile/components/PhoneTaskRow.vue # the card's attention line, amber by design, not an error message
PERMANENT

# `(?&t)` = the inside of one tag, quote-aware so `=>` or `a > b` inside an attribute value does not
# end the tag early.
PRE='(?(DEFINE)(?<t>(?:"[^"]*"|'"'"'[^'"'"']*'"'"'|[^>"'"'"'])*))'
TOK='(?<![\w-])'

# id@@files(v=.vue, vt=.vue+.ts, vc=.vue+.ts also in git-ipc, vm=.vue+.ts under
# mobile only)@@built-in exempt paths
# (|; a name matches a file name or a repo-relative path, a /dir/ matches anywhere in the
# path)@@message@@regex
cat >"$TMP/guards" <<GUARDS
U1@@v@@@@<DialogContent without size=@@<DialogContent\b(?!(?&t)\bsize=)
U2@@v@@@@<DialogContent class sets width, height, padding or gap (size= owns them)@@<DialogContent\b(?&t)\bclass="[^"]*${TOK}(?:w|h|max-w|max-h|min-w|min-h|p|gap)-
U3@@v@@@@role="dialog" outside TextPromptDialog.vue@@role="dialog"
U4@@v@@@@<ToggleGroup/<ToggleGroupItem (the phone app has no toggle group)@@<ToggleGroup(?:Item)?\b
U5@@v@@@@<TabsList/<TabsTrigger (the phone app has no tab strip primitive)@@<Tabs(?:List|Trigger)\b
U6@@vt@@@@tabChipVariants( outside primary tab bars@@tabChipVariants\(
U7@@v@@@@<Button without variant, or retired variant default/secondary/outline/destructive/toolbar-primary/danger@@<Button\b(?:(?!(?&t)\s:?variant=)|(?&t)\svariant="(?:default|secondary|outline|destructive|toolbar-primary|danger)")
U8@@v@@@@<Button without size, or retired size default/xs/sm/lg/icon/icon-xs/icon-lg/icon-sm@@<Button\b(?:(?!(?&t)\s:?size=)|(?&t)\ssize="(?:default|xs|sm|lg|icon|icon-xs|icon-lg|icon-sm)")
U9@@v@@@@Input/NativeSelect/Textarea/InputGroup with size="default" or h-/rounded-/bg-/border-/px-/py- class@@<(?:Input|NativeSelect|Textarea|InputGroup)\b(?:(?&t)\ssize="default"|(?&t)\s:?class="[^"]*${TOK}(?:h|rounded|bg|border|px|py)-)
U10@@v@@@@raw <label>/<select> (use FieldLabel/Label)@@<(?:label|select)\b
U11@@vt@@@@font-bold, font-semibold, font-extrabold or font-black (headings use SectionHeading)@@${TOK}font-(?:bold|semibold|extrabold|black)(?![\w-])
U12@@v@@@@CodiconIcon :size outside 12/13/16/24@@<CodiconIcon\b(?&t)\s:size="(?!(?:12|13|16|24)")\d+"
U13@@v@@@@hand-rolled panel header/toolbar bar (use SectionHeading)@@\bclass="(?=[^"]*${TOK}h-bar(?![\w-]))(?=[^"]*${TOK}gap-1(?![\w.-]))(?=[^"]*${TOK}border-b(?![\w-]))(?:(?=[^"]*${TOK}px-1\.5(?![\w-]))(?=[^"]*${TOK}text-kira-sm(?![\w-]))|(?=[^"]*${TOK}px-2(?![\w-]))(?=[^"]*${TOK}shrink-0(?![\w-])))|\bclass="(?=[^"]*${TOK}h-(?:bar|tabbar)(?![\w-]))(?=[^"]*${TOK}items-center(?![\w-]))(?=[^"]*${TOK}px-)
U14@@v@@@@EmptyMedia variant="icon", or Alert faking an empty state@@<EmptyMedia\b(?&t)\svariant="icon"|<Alert\b(?&t)\sclass="[^"]*${TOK}bg-transparent
U15@@v@@@@PopoverContent width outside w-56/w-80/w-96/w-120/w-auto@@<PopoverContent\b(?&t)\s:?class="[^"]*${TOK}w-(?!(?:56|80|96|120|auto)(?![\w.\[(-]))
U16@@v@@@@DialogClose wrapping an icon-sm Button (use DialogHeader closable)@@<DialogClose\b(?&t)>\s*<Button\b(?&t)\ssize="icon-sm"
U17@@v@@@@search/filter text box (the phone app has no search field primitive)@@<(?:Input|InputGroupInput|input)\\b(?&t)\\s:?placeholder="[^"]*(?:[Ss]earch|[Ff]ilter|[Ff]ind)|<InputGroupAddon\\b(?&t)>\\s*<CodiconIcon\\b(?&t)\\sname="search"
U21@@v@@SectionHeading.vue@@hand-rolled uppercase heading (use SectionHeading)@@${TOK}uppercase(?![\w-])
U22@@v@@@@native title= on an HTML element (use Tooltip)@@<(?:span|div|button|i|li|dd|dt|a|label|Label|p|td|th|tr|img|code|small|section|header)\b(?&t)\s:?title=
U23@@vt@@Spinner.vue|StatusDot.vue@@animate-spin/animate-pulse/codicon-modifier-spin (use Spinner, StatusDot pulse)@@${TOK}animate-(?:spin|pulse)(?![\w-])|codicon-modifier-spin|~spin
U24@@v@@@@Alert class sets width/margin/fill/radius/border/padding, AlertDescription class, or variant="default"@@<Alert\b(?&t)\s:?class="[^"]*${TOK}(?:(?:w|m|mx|my|mt|mb|ml|mr|bg|p|px|py|pt|pb)-|(?:rounded|border)\b)|<AlertDescription\b(?&t)\s:?class="(?!whitespace-pre-wrap")|<Alert\b(?&t)\svariant="default"
U25@@v@@InlineState.vue@@p/div with text-error (use InlineState)@@<(?:p|div)\b(?&t)\s:?class="[^"]*${TOK}text-error(?![\w-])
U26@@vt@@@@retired tone variant err/destructive/note, or a tone alpha (use Badge, Alert, StatusDot)@@<(?:Badge|Alert|DropdownMenuItem)\b(?&t)\svariant="(?:err|destructive|note)"|${TOK}(?:text|bg|border)-(?:ok|warn|info|error)/\d+
U27@@v@@StatusDot.vue@@hand-rolled status dot or pill (use StatusDot, Badge)@@\bclass="(?=[^"]*${TOK}rounded-full(?![\w-]))(?:(?=[^"]*${TOK}size-(?:1\.5|2|2\.5)(?![\w.-]))|(?=[^"]*${TOK}w-2(?![\w.-]))(?=[^"]*${TOK}h-2(?![\w.-]))|(?=[^"]*${TOK}w-2\.5(?![\w.-]))(?=[^"]*${TOK}h-2\.5(?![\w.-])))|<span\b(?&t)\s:?class="(?=[^"]*${TOK}rounded-full(?![\w-]))(?=[^"]*${TOK}px-)
U28@@v@@@@raw checkbox/radio input@@type="(?:checkbox|radio)"
U28@@v@@@@<Switch in a .vue file (there is no switch primitive)@@<Switch\b
U29@@v@@@@TooltipProvider with props (the theme owns the delays), or TooltipContent class other than whitespace-pre-wrap@@<TooltipProvider\b(?!\s*>)|<TooltipContent\b(?&t)\s:?class="(?!whitespace-pre-wrap")
U30@@v@@@@DropdownMenuContent width, or DropdownMenuItem height/padding/gap class@@<DropdownMenuContent\b(?&t)\s:?class="[^"]*${TOK}(?:w|min-w|max-w)-|<DropdownMenuItem\b(?&t)\s:?class="[^"]*${TOK}(?:h|py|px|gap)-
U31@@v@@@@hand-written resize cursor or handle look, or a separator without resizeHandleVariants@@${TOK}cursor-(?:col|row|ew|ns)-resize|<ResizeHandle\b(?&t)\s:?class="[^"]*${TOK}(?:w-|h-|bg-|shadow|cursor|outline)|(?s)\A(?!.*resizeHandleVariants).*role="separator"
U32@@v@@@@scrollbar styling in a component (use scrollbar-none, base.css)@@\[scrollbar-|${TOK}scrollbar-(?!none(?![\w-]))[\w-]+|::-webkit-scrollbar
U33@@v@@@@keyboard hint text (use Kbd)@@Cmd/Ctrl|\(\{\{\s*formatShortcut
U34@@vt@@@@colour literal in app code (use tokens)@@(?:["'\`\[(]|:\s*)#(?:[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?|(?=[0-9]*[a-fA-F])[0-9a-fA-F]{3,4}|(?<d>\d)\k<d>\k<d>\k<d>?)\b|${TOK}(?:bg|text|border)-(?:black|white)(?![\w-])
U35@@v@@@@outline-none, border-focus, not-allowed cursor or odd disabled opacity (one focus and disabled recipe)@@${TOK}outline-(?:none|hidden|0)(?![\w-])|focus:outline|focus-visible:outline-|${TOK}focus(?:-visible|-within)?:border-focus|${TOK}cursor-not-allowed|${TOK}disabled:opacity-(?!50(?![\w-]))|data-\[off\]
U36@@v@@@@hand-rolled box (use Card)@@\bclass="(?=[^"]*${TOK}rounded-kira(?:-sm)?(?![\w-]))(?=[^"]*${TOK}border(?![\w-]))(?=[^"]*${TOK}(?:p|px|py)-)|\bclass="(?![^"]*${TOK}inline-flex(?![\w-]))(?=[^"]*${TOK}rounded-kira(?:-sm)?(?![\w-]))(?=[^"]*${TOK}bg-(?:elevated|field)(?![\w-]))(?=[^"]*${TOK}(?:p|px|py)-)
U37@@vt@@rowVariants.ts@@raw table markup, density formula, or hand-rolled row state (use rowVariants)@@<(?:table|thead|tbody|tr|th|td)\b|rowDensity\s*===|${TOK}(?:hover:)?bg-select(?![\w-])
U38@@v@@@@scale leftovers: text-kira-xs, stock text size/radius, text-[Npx], raw h-5..h-12@@${TOK}text-kira-xs(?![\w-])|${TOK}text-(?:xs|sm|base|lg|xl|2xl)(?![\w-])|${TOK}text-\[\d|${TOK}rounded(?:-md|-lg|-xl)?(?![\w-])|${TOK}h-(?:5|6|7|8|9|10|12)(?![\w.-])
U39@@vt@@/behaviour/!|/testing/!@@instanceof Error ? message : String (use errorText)@@instanceof\s+Error\s*\?\s*[\w.]+\.message\s*:\s*String\(
U40@@vt@@/behaviour/!|/testing/!@@@keydown.<modifier>, @keydown.context-menu or onKeyStroke (the phone app has no key chords)@@@keydown\.(?:meta|ctrl|alt|shift)|@keydown\.context-menu|\bonKeyStroke\(
U41@@vt@@/behaviour/!|/testing/!|keys.ts@@raw metaKey/ctrlKey read (use SHORTCUTS)@@\.(?:metaKey|ctrlKey)\b
U42@@vt@@/behaviour/!|/testing/!@@useClipboard or navigator.clipboard (use copyOrReportError)@@useClipboard\(|navigator\.clipboard
U43@@vt@@/behaviour/!|/testing/!@@direct web storage (use usePersistedState)@@use(?:Local)?Storage(?:<[^>]*>)?\(|\blocalStorage\.|\bsessionStorage\b
U44@@vt@@/behaviour/!|/testing/!@@useVirtualizer (the phone app has no virtual list)@@useVirtualizer\(
U45@@vt@@/behaviour/!|/testing/!@@reka splitter, pointer capture or useDraggable (use ResizeHandle, usePaneResize)@@<(?:ResizablePanelGroup|ResizablePanel|ResizableHandle|KuiColumnResizeHandle|DockResizeHandle|AdePanelResizeHandle)\b|setPointerCapture|import\b[^;]*\buseDraggable\b[^;]*from '@vueuse/core'
U46@@vt@@/behaviour/!|/testing/!@@numeric timer delay or setTimeout/setInterval (use TIMING with VueUse)@@\b(?:useDebounceFn|useThrottleFn|useIntervalFn|useTimeoutFn)\((?:[^()]|\([^()]*\))*,\s*\d[\d_]*\s*[,)]|\b(?:refDebounced|watchDebounced)\((?:[^()]|\([^()]*\))*,\s*(?:\d[\d_]*\s*[,)]|\{[^}]*\bdebounce:\s*\d)|refetchInterval:\s*\d|const \w*(?:DEBOUNCE|DELAY|POLL|TICK|INTERVAL)\w*_MS\s*=\s*\d|(?:debounce|delay):\s*\d{2,}|copiedDuring|\bsetTimeout\(|\bsetInterval\(
U47@@vt@@/behaviour/!|/testing/!@@ArrowUp/ArrowDown, or role listbox/tree (the phone app has no key-driven list)@@'Arrow(?:Down|Up)'|role="(?:listbox|tree)"
U48@@vt@@/behaviour/!|/testing/!@@RowContextMenu or useRowMenu (use the context menu store)@@<RowContextMenu\b|useRowMenu\(
U49@@v@@/behaviour/!|/testing/!@@AdeConfirmDialog, window.confirm or a local ConfirmDialog (use ConfirmDialogView)@@<AdeConfirmDialog\b|window\.confirm|import ConfirmDialog from '\.\./components/
U50@@vt@@/behaviour/!|/testing/!@@input committing on blur and Enter, or useCommitField (the phone app commits on an explicit action)@@<(?:input|Input|InputGroupInput)\b(?=(?&t)\s@blur=)(?=(?&t)\s@keydown\.enter)|useCommitField\(
U51@@vt@@/behaviour/!|/testing/!@@hand-rolled pending ref (use useAsyncAction or mutation.isPending)@@const \w*(?:[Bb]usy|[Pp]ending|[Ss]aving|[Ll]oading|[Ss]ubmitting|[Rr]unning|[Dd]eleting|[Rr]etrying|[Cc]opying|[Ss]ending|[Rr]efreshing|[Rr]econnecting)\s*=\s*ref\b
U52@@vt@@/behaviour/!|/testing/!|/theme/src/format.ts|/theme/src/i18n/number.ts@@locale or Intl formatting, useTimeAgo, local format helper (use behaviour/format)@@toLocaleString\(|toLocaleDateString|toLocaleTimeString|Intl\.(?:NumberFormat|DateTimeFormat|RelativeTimeFormat)|useTimeAgo\(|function (?:plural|formatDuration|formatElapsed|formatSize|formatTime|formatMs)\b
U53@@vt@@/behaviour/!|/testing/!|queryClient.ts@@own QueryClient or a query option restating the createQueryClient default@@new QueryClient\b|retry:\s*false|refetchOnWindowFocus:\s*false|staleTime:\s*(?:Infinity|Number\.POSITIVE_INFINITY)
U53@@v@@/behaviour/!|/testing/!@@explicit queryClient argument in a component (inject it with useQueryClient)@@,\s*queryClient\s*,?\s*\)
U54@@v@@/behaviour/!|/testing/!@@v-if on isLoading/isError (use QueryState)@@v-(?:else-)?if="[^"]*\.(?:isLoading|isError)\b
U55@@vt@@/behaviour/!|/testing/!@@onMutate (use optimisticUpdate)@@onMutate:
U56@@vt@@/behaviour/!|/testing/!@@localeCompare, Collator or lowercase includes (use matchesQuery, compareNatural)@@localeCompare\(|new Intl\.Collator|\.toLowerCase\(\)\.includes\(
U57@@vt@@/behaviour/!|/testing/!@@manual scroll-to-end or scrollIntoView@@scrollTop\s*=\s*\w+(?:\.value)?\.scrollHeight|scrollIntoView\(
U58@@vt@@/behaviour/!|/testing/!@@computeFloatPosition or pointReference@@computeFloatPosition|pointReference
U59@@vt@@/behaviour/!|/testing/!@@placeholder dash literal (use displayValue)@@(?:\?\?|\|\|)\s*'(?:—|-)'|return\s+'(?:—|-)'
U60@@vt@@/behaviour/!|/testing/!@@vue-draggable-plus (use useSortableReorder)@@from 'vue-draggable-plus'
U61@@vt@@/behaviour/!|/testing/!@@empty catch (give a reason comment or surface the error)@@catch\s*(?:\(\w*\))?\s*\{\s*\}|\.catch\(\(\)\s*=>\s*(?:\{\s*\}|undefined)\)
U62@@vt@@/behaviour/!|/testing/!@@manual focus() (use useFocusReturn)@@\.focus\(\)|nextTick\([^)]*\.focus
U72@@vt@@@@@lucide/vue import outside the theme ui primitives (use CodiconIcon, ICON)@@['"]@lucide/vue
U73@@vt@@/theme/src/icons.ts@@retired icon name gear/settings/kebab-vertical/pencil, or a 'codicon-' string literal (use ICON)@@(?<!<slot )\b(?:name|icon)(?:=|:\s*)["']{1,2}(?:gear|settings|kebab-vertical|pencil)["']|['"\x60]codicon-
U74@@v@@EmptyState.vue@@<Empty outside EmptyState.vue (use EmptyState)@@<Empty\b
U75@@vt@@@@duration-, ease-, animate-in, animate-out outside theme (motion tokens own them)@@${TOK}(?:duration|ease)-[\w\[]|${TOK}animate-(?:in|out)(?![\w-])
U76@@vt@@sortableReorder.ts@@ghostClass/chosenClass outside sortableReorder.ts (use SORTABLE_GHOST_CLASS; no chosen class)@@\b(?:ghost|chosen)Class:
U77@@vt@@@@bare void on a bridge call (await it, or give the error a surface)@@\bvoid\s+(?:(?:ctx|props)\.)?(?:control|bridge)\.\w+\(
U79@@vt@@@@direct linkOpenExternal or LinkService.OpenExternal@@linkOpenExternal\(|LinkService\.OpenExternal\(
U80@@v@@@@ShowMoreButton render cap@@(?s)\A(?!.*useCappedList\().*ShowMoreButton
U80@@vt@@/behaviour/!|/testing/!@@hand-rolled render cap@@capRows\(|_ROW_CAP\b
U81@@vt@@@@empty .catch(() => {}) (give the error a surface)@@\.catch\(\s*\(\s*\w*\s*\)\s*=>\s*\{\s*\}\s*\)
U82@@vc@@@@.slice(0, 7|8) on a sha (a short sha is 7 characters)@@\.slice\(\s*0\s*,\s*[78]\s*\)
U82@@vm@@@@h-11, size-11 or min-h-11 in mobile (use h-touch, size-touch, min-h-touch)@@${TOK}(?:h|size|min-h)-11(?![\w.-])
U83@@v@@@@variant="ghost" outside DialogHeader (use toolbar, link or a tone)@@variant="ghost"|'ghost'
U84@@v@@@@<Button class sets a size (the size variants own h-touch, size-touch, h-control-sm, h-auto p-0)@@<Button\b(?&t)\s:?class="(?:[^"]*${TOK}(?:h-touch|size-touch|h-control-sm)(?![\w.-])|(?=[^"]*${TOK}h-auto(?![\w-]))(?=[^"]*${TOK}p-0(?![\w-])))
U85@@v@@@@<EmptyState class sets padding or fill (use the fill prop)@@<EmptyState\b(?&t)\s:?class="[^"]*${TOK}(?:(?:p|px|py)-|h-full(?![\w-])|flex-1(?![\w-]))
U86@@vt@@@@z-index off the token ladder (use z-(--kira-z-*) tiers; in-pane z-0..3)@@${TOK}z-(?:\d{2,}|\[)
U87@@v@@@@<details (no disclosure primitive)@@<details\b
U88@@vt@@EmptyState.vue|PairScreen.vue@@off-scale density (scale is 0.5, 1, 1.5, 2, 3, 4)@@${TOK}(?:gap|gap-x|gap-y|p|px|py|mt|mb|my|pt|pb)-(?:0\.25|1\.25|1\.75|2\.5|3\.5|5|6|7|8|10|12)(?![\w.-])
U89@@vt@@@@cursor-pointer outside link owners, or cursor-help/copy (controls and rows are cursor-default)@@${TOK}cursor-(?:pointer|help|copy)(?![\w-])
U90@@vt@@rowVariants.ts|sortableReorder.ts@@hover tone override, or opacity as muted or state (use tone, rowVariants muted/disabled, SORTABLE_GHOST_CLASS)@@hover:text-(?:ok|error|warn|primary)(?![\w-])|${TOK}opacity-(?:40|60|70|75|80)(?![\w.-])|(?<![\w:-])opacity-50(?![\w.-])
U91@@vt@@@@hand-written truncate, or tooltip-wrapped truncate, also a TextTooltip repeating the truncated text (use TruncatedText)@@overflow-hidden text-ellipsis whitespace-nowrap|<TooltipTrigger\b(?&t)>\s*<(?:span|div|button)\b(?&t)\s:?class="[^"]*${TOK}truncate(?![\w-])|<TextTooltip\b(?&t)\s:text="(?<u91>[^"]+)"(?&t)>\s*<(?:span|div|button|Badge)\b(?&t)\s:?class="[^"]*${TOK}truncate(?![\w-])[^"]*"(?&t)>\s*\{\{\s*\k<u91>\s*\}\}
U92@@v@@@@<Button :disabled carries a pending flag, or Spinner inside Button (use pending)@@<Button\b(?&t)\s:disabled="[^"]*(?i:pending|busy|saving|loading|running|installing|committing)|(?s)<Button\b(?&t)(?<!/)>(?:(?!</Button>).)*?<Spinner\b
U93@@vt@@/theme/src/format.ts|/testing/!@@toFixed or {{ }}% (use formatPercent, formatBytes, formatDuration)@@toFixed\(|\}\}%
U94@@v@@@@heading element without text-kira-lg font-medium@@<h[1-6]\b(?!(?=(?&t)\sclass="[^"]*${TOK}text-kira-lg(?![\w-]))(?=(?&t)\sclass="[^"]*${TOK}font-medium(?![\w-])))
U95@@v@@@@hand hint paragraph (use FieldDescription)@@<p\b(?&t)\s:?class="(?=[^"]*${TOK}text-kira-sm(?![\w-]))(?=[^"]*${TOK}text-(?:muted-foreground|subtle)(?![\w-]))
U97@@v@@@@kebab-case emit, 'update:modelValue', or *TestId prop (use camelCase emits, defineModel, *Testid)@@defineEmits<\{[^}]*'[a-z]+-[a-z]|'update:modelValue'|\b\w+TestId\b
U98@@vt@@@@fixed row height@@rowHeight:\s*\(\)\s*=>\s*\d|const \w*ROW_HEIGHT\w*\s*=\s*\d
U99@@vt@@@@log scope not a camelCase module id@@\blog(?:Warn|Error)\(\s*(?!'[a-z]+(?:[A-Z][a-z0-9]*)*(?:\.[a-z][A-Za-z0-9]*)?')(?:'|"|\x60)|\bfireAndForget\((?:[^()]|\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\))*?,\s*(?:'(?![a-z]+(?:[A-Z][a-z0-9]*)*(?:\.[a-z][A-Za-z0-9]*)?')[^']*'|"[^"]*"|\x60[^\x60]*\x60)\s*,?\s*\)
U100@@v@@@@form <DialogContent without dirty (the discard guard)@@(?s)\A(?=.*<DialogContent\b)(?=.*(?:<Input\b|<Textarea\b|<MonacoHost\b|<AutocompleteField\b|<NativeSelect\b))(?!.*<DialogContent\b(?&t)\s:?dirty(?![\w-]))
U101@@v@@@@Badge variant="count" outside attention owners (a plain count is rowMeta)@@<Badge\b(?&t)\svariant="count"
U102@@v@@@@shortSha(/shortId( in a component@@\bshort(?:Sha|Id)\(
U103@@vt@@@@bare .sort() (end on a stable key)@@\.sort\(\)
U104@@v@@@@toolbar divider primitive required (P351)@@class="[^"]*(?:\bw-px\b[^"]*\bh-3\.5\b|\bh-3\.5\b[^"]*\bw-px\b)
U104@@v@@@@toolbar divider primitive required (P351)@@<Separator\b(?&t)\sorientation="vertical"
U105@@vt@@@@repeating gradient texture (surfaces are flat tokens)@@repeating-(?:linear|radial|conic)-gradient
U106@@v@@@@filled button (outline or toolbar; see P525 rules)@@<(?:Button|TooltipIconButton|SplitButton)\b(?&t)\s:?class="[^"]*${TOK}bg-(?:primary|agent|tone-[a-z]+-solid|ok|warn|error|info)(?![\w/-])
U107@@v@@@@icon in a dialog header (title, description and actions only)@@(?s)<DialogHeader\b(?&t)>(?:(?!</DialogHeader>|<Button\b|<TooltipIconButton\b).)*?<(?:CodiconIcon|EngineIcon|svg)\b
U108@@v@@@@toolbar pressed look by class (use aria-pressed / aria-expanded; the toolbar variant draws it)@@<(?:Button|TooltipIconButton)\b(?&t)\s:class="[^"]*'bg-field
U110@@v@@@@Checkbox restyled: size, colour, fill or shape class, or a check icon child (the primitive draws the 14px box and its CheckIcon; classes place it only)@@<Checkbox\b(?&t)\s:?class="[^"]*${TOK}size-|(?s)<Checkbox\b(?&t)(?<!/)>(?:(?!</Checkbox>).)*?<CodiconIcon\b|<Checkbox\b(?&t)\s:?class="[^"]*${TOK}(?:bg-|border-|rounded|text-)
U111@@v@@@@PopoverContent padding or gap class (default form popover, or flush for a list popover)@@<PopoverContent\b(?&t)\s:?class="[^"]*${TOK}(?:p|px|py|pt|pb|gap)-
U112@@v@@DetailHeader.vue@@heading element outside DetailHeader (titles DetailHeader, sections SectionHeading)@@<h[1-6]\b
U113@@v@@@@KeyValueList class sets grid, gap, type or alignment (use density)@@<KeyValueList\b(?&t)\s:?class="[^"]*${TOK}(?:grid-cols-|gap-|text-|font-|items-|py-|\[&)
U113@@v@@KeyValueList.vue@@hand key-value grid or raw <dl> (use KeyValueList)@@${TOK}grid-cols-\[(?:auto|max-content|72px|7\.5rem)_(?:1fr|minmax\(0,1fr\))\]|<dl\b
U114@@v@@/ade/v2/plan/@@ADE tone class off the plan board (theme tones and Badge elsewhere, P672 D1)@@${TOK}(?:text|bg|border)-tone-[a-z]
U115@@vt@@@@font-mono (use font-data)@@${TOK}font-mono(?![\w-])
U116@@v@@@@toned icon in a hand menu entry (menu icons stay muted)@@(?s)<DropdownMenu(?:RadioItem|CheckboxItem|Label|SubTrigger)\b(?:(?!</DropdownMenu(?:RadioItem|CheckboxItem|Label|SubTrigger)>).)*?<CodiconIcon\b(?&t)\s:?class="[^"]*${TOK}text-(?:ok|warn|error|info|tone-)
U117@@v@@@@tabs or segmented tabs inside a form field (a form value is variant choice)@@(?s)<(?:Field|FieldSet)\b(?&t)(?<!/)>(?:(?!</(?:Field|FieldSet)>).)*?<SecondaryTabs\b(?!(?&t)\svariant="choice")|(?s)<DialogBody\b(?&t)(?<!/)>(?:(?!</DialogBody>).)*?<SecondaryTabs\b(?&t)\svariant="segmented"
U118@@v@@@@DialogBody class other than min-h-* (only flush and min-h-*, RD.5); flush body never re-adds p-3@@<DialogBody\b(?&t)\s:?class="(?!min-h-[\w.\[\]-]+")|<DialogBody\b(?=(?&t)\sflush\b)(?&t)>\s*(?:<template\b(?&t)>\s*)?<div\b(?=(?&t)\sclass="[^"]*${TOK}p-3\b)
U120@@v@@@@link Button not size inline (RB.1)@@<Button\b(?=(?&t)\svariant="link")(?!(?&t)\ssize="inline")
U121@@v@@@@DialogDescription inside DialogBody (intro text is the header description, RD.4)@@(?s)<DialogBody\b(?&t)(?<!/)>(?:(?!</DialogBody>).)*?<DialogDescription\b
U122@@v@@@@hand DropdownMenuItem (menus are built from a MenuItem[]; radio, checkbox and label blocks are other tags, RM.1)@@<DropdownMenuItem\b
U124@@v@@PhoneTaskCard.vue@@Card class sets padding, gap, type, fill, border, opacity or row layout, or binds :class (variant inset, section or list; state shows through a Badge; a row is never a Card, RC.1-RC.3)@@<Card\b(?&t)\s:?class="[^"]*${TOK}(?:font-data|whitespace-pre|flex-row|justify-between|p-|px-|py-|pt-|pb-|gap-|text-kira|text-muted|text-subtle|border|opacity-|bg-|rounded|shadow)|<Card\b(?&t)\s:class=
U123@@v@@@@plain-text Tooltip triple (use TextTooltip; text and kbd: TextTooltip :kbd, RT.1)@@(?s)<Tooltip(?:\s+(?:v-if|v-else-if|v-for|:key)="[^"]*"|\s+v-else(?![-\w]))*\s*>\s*<TooltipTrigger as-child>(?:(?!</TooltipTrigger>|<Tooltip\b).)*</TooltipTrigger>\s*<TooltipContent(?:\s+(?:v-if|data-testid|side)="[^"]*")*\s*>\s*(?:\{\{(?:(?!\}\}).)*\}\}|[^<{]+)\s*(?:<Kbd>\{\{(?:(?!\}\}).)*\}\}</Kbd>\s*)?</TooltipContent>\s*</Tooltip>
U125@@vt@@/ade/v2/plan/|/ade/v2/tones.ts|/ade/v2/pr/PrGlyph.vue@@ADE pastel map, tone token or toned AdeChip off the plan board (theme tones, Badge, statusTone.ts; P672 D1)@@\b(?:TONE_TEXT_CLASS|TONE_TAG_CLASS|SOLID_CLASS)\b|${TOK}(?:ring|outline|fill|stroke)-tone-[a-z]|--color-tone-|<AdeChip\b(?![^>]*\s:color=)
U126@@v@@@@SecondaryTabs tabs, segmented or text with a size (only choice sizes to its host; tabs and segmented keep the default, RTa.1)@@<SecondaryTabs\b(?!(?&t)\svariant="choice")(?&t)\s:?size=
U127@@v@@@@EmptyState media holding a CodiconIcon or Spinner (icon prop is muted; loading prop for a spinner, RE.2)@@(?s)<EmptyState\b(?&t)(?<!/)>(?:(?!</EmptyState>).)*?<template\s+#media>\s*<(?:CodiconIcon|Spinner)\b
U128@@vt@@PairScreen.vue@@text-kira-xl off the landing hero (detail values are text-kira-lg, RTy.1)@@${TOK}text-kira-xl(?![\w-])
U129@@vt@@@@arbitrary shadow (shadows come from the elevation tiers, RBo.3)@@${TOK}!?shadow-\[
U130@@v@@SectionHeading.vue|PairScreen.vue@@hand case or tracking outside header primitives (RTy.3)@@${TOK}(?:uppercase|normal-case|tracking-(?:tighter|tight|normal|wide|wider|widest))(?![\w-])
U131@@v@@@@EmptyState without icon or loading (RE.2)@@<EmptyState\b(?!(?&t)\s(?::?icon|loading)(?=[\s=/>]))
U132@@vt@@AdeActivityIcon.vue@@border-l-3 or border-2 off the plan board and glyph outlines (RBo.2)@@${TOK}!?(?:border-l-3|border-2)(?![\w-])
U133@@v@@@@form control without id, aria-label or aria-labelledby (RF.1; FieldLabel for/id, or aria-label in bars, rows and cells; a v-bind of attrs forwards the caller's name)@@<(?:Input|Textarea|NativeSelect|InputGroupInput|InputGroupTextarea|NumberStepperInput|AutocompleteField)\b(?!(?&t)\s(?:(?::?id|:?aria-label|:?aria-labelledby)=|v-bind="[$]?attrs"))
U134@@v@@@@labelled toolbar Button without leading icon (RB.2; CodiconIcon 13 first, select-like trigger ends chevron-down)@@<Button\b(?=(?&t)\svariant="toolbar")(?=(?&t)\ssize="kira")(?!(?&t)\s:?aria-pressed=)(?&t)>(?!(?:(?!</Button\s*>)[\s\S])*?name="chevron-down")\s*(?!<(?:CodiconIcon|Spinner|EngineIcon)\b)(?!</Button)\S
U135@@v@@@@Kbd inside Button (Button kbd prop)@@<Button\b(?&t)>(?:(?!</Button\s*>)[\s\S])*?<Kbd\b
U136@@v@@@@styled text in DialogFooter (#start sets text-kira-sm text-subtle; bare span)@@<DialogFooter\b(?&t)>(?:(?!</DialogFooter\s*>)[\s\S])*?(?:<FieldDescription\b|<span\b(?=(?&t)\sclass="[^"]*${TOK}text-(?:kira-sm|muted-foreground|subtle)\b))
U137@@v@@@@dialog-danger footer without DialogContent destructive (RD.7)@@<DialogContent\b(?!(?&t)\s:?destructive\b)(?&t)>(?:(?!</DialogContent\s*>)[\s\S])*?<DialogFooter\b(?&t)>(?:(?!</DialogFooter\s*>)[\s\S])*?variant="dialog-danger"
U138@@v@@@@FieldError as last DialogBody child (failure is an error Alert, RD.6)@@</FieldError\s*>\s*(?:</template\s*>\s*)*</DialogBody\s*>
U139@@v@@@@two adjacent emphasised buttons (one emphasised button rightmost, RD.2)@@<Button\b(?=(?&t)\svariant="dialog-(?:danger|primary|approve)")(?&t)>(?:(?!</Button\s*>)[\s\S])*</Button\s*>\s*(?:<!--(?:(?!-->)[\s\S])*-->\s*)?<Button\b(?=(?&t)\svariant="dialog-(?:danger|primary|approve)")
U140@@v@@@@dismiss label on an emphasised button (Close, Done, Dismiss are dialog)@@<Button\b(?=(?&t)\svariant="dialog-(?:primary|approve|danger)")(?&t)>(?:(?!</Button\s*>)[\s\S])*?t\('common\.(?:done\.status|action\.close\.label|action\.dismiss\.label)'\)
U146@@v@@@@hand title bar title@@(?s)\A(?=.*<TitleBarBase\b).*\bclass="(?=[^"]*${TOK}text-kira-md(?![\w-]))(?=[^"]*${TOK}font-medium(?![\w-]))
U141@@v@@@@menu indicator override (the primitive draws the codicon check, RM.2)@@<template #indicator-icon\b
U142@@v@@@@disabled Tooltip wrapper (render the trigger bare, RT.1)@@<Tooltip\b(?&t)\s:disabled="true"
U143@@v@@@@TextTooltip around an icon-only Button (use TooltipIconButton, RT.1)@@(?s)<TextTooltip\b(?&t)(?<!/)>\s*<Button\b(?&t)\ssize="(?:kira-icon|icon-sm|touch-icon|title)"
U144@@v@@@@Kbd inside a TooltipIconButton body (use :kbd, RT.1)@@(?s)<TooltipIconButton\b(?&t)(?<!/)>(?:(?!</TooltipIconButton>).)*?<Kbd\b
U145@@v@@@@margin or padding class on a popover bar control (RP.1)@@(?s)\A(?=.*<PopoverContent\b).*?<(?:SecondaryTabs|SearchField)\b(?&t)\s:?class="[^"]*${TOK}(?:m|mx|my|mt|mb|ml|mr|p|px|py)-
U152@@v@@@@hand toggle (icon toggle is TooltipIconButton :pressed; a single pick is a rowVariants list)@@<Button\b(?=(?&t)\svariant="toolbar")(?&t)\s:?aria-pressed=|<Toggle\b(?&t)\s:?variant=
U147@@v@@@@readable warn or note token outside Alert (use text-warn or text-info, RCo.1)@@${TOK}text-(?:warn|note)-text(?![\w-])
U148@@v@@@@spin attribute on CodiconIcon (use Spinner, RS.1)@@<CodiconIcon\b(?&t)\s:?spin\b
U149@@v@@@@tone class or TONE_TEXT in a bound class on a toolbar button (use tone or data-tone)@@(?:<TooltipIconButton\b|<Button\b(?=(?&t)\svariant="toolbar"))(?&t)\s:?class="[^"]*${TOK}text-(?:ok|warn|error|info)(?![\w-])|(?:<TooltipIconButton\b|<Button\b(?=(?&t)\svariant="toolbar"))(?&t)\s:class="[^"]*(?:TONE_TEXT\[|'text-(?:ok|warn|error|info)')
U150@@v@@@@toned action icon (action icons stay muted, RI.2)@@<CodiconIcon\b(?=(?&t)\sname="(?:play|debug-stop|debug-start|run-all|debug-restart|debug-pause)")(?&t)\s:?class="[^"]*${TOK}text-(?:ok|warn|error|info)(?![\w-])
U153@@v@@@@hand depth indent (use rowIndent)@@paddingLeft:\s*\x60[^\x60]*\bdepth\b
U154@@v@@@@Disclosure trigger or content class (use the meta prop; content spacing is built in)@@<Disclosure\b(?&t)\s:?(?:trigger-class|content-class)=
U155@@v@@@@hand pane frame or window body@@\bclass="(?=[^"]*${TOK}rounded-kira(?![\w-]))(?=[^"]*${TOK}bg-bg(?![\w-]))|\bclass="(?=[^"]*${TOK}bg-chrome(?![\w-]))(?=[^"]*${TOK}px-1\.5(?![\w.-]))(?=[^"]*${TOK}pb-0\.5(?![\w.-]))
U156@@v@@@@text glyph as icon or status (use CodiconIcon or StatusDot)@@>\s*(?:✕|✓|▶|●|•|→|↔|↩)\s*<|\?\s*'(?:●|•)'(?!\.repeat)
U157@@v@@@@FieldError as a pane or section failure (padded; use EmptyState, Alert or InlineState)@@<FieldError\b(?&t)\s:?class="[^"]*${TOK}p[xy]?-
U158@@v@@@@FieldDescription as an empty state (use InlineState kind empty)@@<FieldDescription\b(?&t)>\s*\{\{\s*t\('[^']*\.(?:empty|none)\b|<FieldDescription\b(?&t)\sdata-testid="[^"]*-(?:empty|none)"
U159@@v@@@@untoned chip Badge (use the default Badge)@@<Badge\b(?=(?&t)\svariant="chip")(?!(?&t)\s:?(?:class|style)=)(?&t)>
U160@@v@@@@hand required asterisk (use FieldLabel required)@@class="text-error"(?&t)?>\s*\*
U161@@v@@@@default-size form control in a bar (use size="kira")@@<(ViewToolbar|PanelHeader|PopoverBar)\b(?&t)>(?:(?!</\2\s*>)[\s\S])*?<(?:NativeSelect|Input)\b(?!(?&t)\ssize=)(?&t)
U163@@v@@@@relative time as bare template text (use RelativeTime)@@\{\{\s*formatRelative\(
U165@@vt@@@@log tail constants outside logTail.ts@@\b(?:LOG_)?(?:MAX_LINES|TAILS)\s*=\s*[\[\d]
U166@@vt@@@@hand save-conflict alert@@common\.action\.overwrite\.label
U167@@vt@@@@hand config form problem alert@@common\.configForm\.problem\.status
U168@@vt@@@@hand reset-to-default button@@common\.action\.resetToDefault\.label
U169@@vt@@@@hand drop indicator@@['"](?=[^'"]*${TOK}h-0\.5(?![\w-]))(?=[^'"]*${TOK}bg-select-edge(?![\w-]))
U170@@vt@@@@hand window tab strip@@['"](?=[^'"]*${TOK}h-tabbar(?![\w-]))(?=[^'"]*${TOK}min-h-0(?![\w-]))(?=[^'"]*${TOK}bg-chrome(?![\w-]))
U171@@v@@@@hand copy icon button (use TooltipIconButton and copyOrReportError)@@(?<![\w:-])icon="copy"|:icon="(?:ICON\.copy|copied\b[^"]*)"
U172@@vt@@format.ts@@hand masked value@@(?:•){4}|'•'\.repeat\(
U173@@v@@RelativeTime.vue@@standalone instant via useRelativeTime (use RelativeTime)@@\buseRelativeTime\(
U174@@v@@@@hand mark element@@<mark[\s>]
U175@@vt@@@@hand meta link classes (use Button variant link-meta)@@${TOK}decoration-border(?![\w-])
U176@@v@@@@QueryState error slot with hand Retry or Alert (use QueryState errorLabel, errorTestid)@@#error="\{[^"]*\bretry\b|#error="[^"]*"\s*>\s*<Alert\b
U179@@vt@@@@byte size passed as a count (use formatBytes, {size})@@\bcount:\s*(?:[\w.]+\.)?(?:bytes|\w*Bytes)\b
U181@@vt@@@@JSON.parse/stringify pretty-print@@JSON\.stringify\(\s*JSON\.parse\(
U186@@vt@@@@hand value reveal toggle@@common\.secret\.show\.label|common\.hideValue\.label|docker\.env\.revealValue|(?s:import MaskedValue\b.*?(?:icon="eye"|'eye'))
U187@@vt@@approvalFooter.ts@@hand approval origin text (use approvalRequester)@@\.client,\s*\w+\.cwd,\s*\w+\.task\b
U188@@vt@@/behaviour/!|/testing/!@@hand async error ref (use useAsyncAction, useMutationAction, useTaskAction)@@(?<!this\.)\b\w+\.value\s*=\s*errorText\(|\b\w*(?:[Ee]rror|[Ff]ailure)\.value\s*=\s*err\s*;
U189@@vt@@/behaviour/!|/testing/!@@errorText alias (call errorText, or let the action describe)@@\bconst \w+ = \(\w+: unknown\): string => errorText\(\w+\);
U190@@vt@@queryClient.ts|asyncAction.ts@@per-call TanStack networkMode (set it in createQueryClient defaultOptions)@@\bnetworkMode\s*:\s*['"]
U191@@vt@@@@hand page module re-export@@\bexport const \w+ = store\.(?:pageVersion|bumpPageVersion|setPage|getPage|drop|dropForPrefix|totalRetainedBytes|setVisibleWindow)\b
U194@@vt@@@@hand cell match builder@@\(row, col, start, end\) => \(\{\s*row,\s*col,\s*start,\s*end,?\s*\}\)
U204@@v@@@@log view finds (filter lines; no FindBar or hand match beside LogLines)@@(?s)\A(?=.*<LogLines\b).*(?:<FindBar\b|\bmatchesQuery\()
U205@@vt@@@@hand conflict check@@\??\.code\s*[!=]==\s*'E_CONFLICT'
U206@@vt@@@@hand base-hash draft@@\bbaseHash\s*[:=]\s*(?:ref|shallowRef)\(
U207@@v@@@@hand config file dialog@@(?s)\A(?=.*\buseConfigFormDraft\().*<Dialog\b
U210@@v@@@@task step action without its tone (variant="dialog" or icon variant="toolbar" with :outline="action.tone", no class tone or bound class, P692, P709)@@<(?:Button|TooltipIconButton)\b(?=(?&t)\s:data-testid="\x60ade-task-action-)(?:(?!(?&t)\s:outline="action\.tone")|(?!(?&t)\svariant="(?:dialog|toolbar)")|(?=(?&t)\s:class=)|(?=(?&t)\sclass="[^"]*${TOK}(?:border|text|bg|outline)-))
U212@@v@@@@dismiss-only button in a dialog footer (the header X closes; keep buttons with their own outcome, P696)@@<DialogFooter\b(?&t)>(?:(?!</DialogFooter\s*>)[\s\S])*?(?:<DialogClose\b|t\('common\.action\.(?:cancel|close)\.label'\))
U213@@vt@@@@progress or success toast (the op chip and the Operations panel show progress and result; toast only errors, P698)@@\btoast(?:\.(?:loading|success|promise|info|warning|message|custom))?\(
U215@@vt@@ade/v2/pr/prGlyph.ts@@PR status icon outside prGlyph (use PR_STATE_GLYPH, CHECK_GLYPH, REVIEW_GLYPH, P706)@@['\"](?:git-pull-request-(?:draft|closed)|request-changes)['\"]
U216@@vm@@@@hand-rolled task ground in mobile (use ColourBand, rowVariants banded or @ade/plan/taskGrid)@@${TOK}BAND(?![\w-])|${TOK}(?:hover:)?bg-\(--band(?:-hover)?\)
U217@@v@@@@raw <button>, <a>, <input> or <textarea> (use the shadcn-vue primitive; a link is Button as-child)@@(?s)<Button\b(?=(?&t)\sas-child)(?&t)>\s*<a\b(*SKIP)(*FAIL)|<(?:button|a|input|textarea)\b
U218@@v@@/components/PhoneTaskCard.vue@@RouterLink with its own class, or outside Button as-child (PhoneTaskCard is the one pressed card)@@(?s)<Button\b(?=(?&t)\sas-child)(?&t)>\s*<RouterLink\b(?!(?&t)\s:?class=)(*SKIP)(*FAIL)|<RouterLink\b
U219@@v@@/components/PhoneSection.vue@@hand section wrapper around SectionHeading (use PhoneSection)@@<div\b(?=(?&t)\sclass="[^"]*${TOK}px-1\.5 pt-3)(?&t)>(?:(?!</div>)[\s\S])*?<SectionHeading\b
U220@@vm@@@@hand ruled row (use PhoneListRow)@@<(?!header\b)[\w-]+\b(?&t)\sclass="(?=[^"]*${TOK}border-b(?![\w-]))(?=[^"]*${TOK}px-3(?![\w-]))(?=[^"]*${TOK}py-3(?![\w-]))
U221@@v@@@@span holding a whole error or warning (use Alert or InlineState)@@<span\b(?&t)\sclass="[^"]*${TOK}text-(?:error|warn)(?![\w-])
GUARDS

# hits: "U<n> path"
: >"$TMP/hits"
: >"$TMP/used_exempt"
: >"$TMP/msgs"
gn=0
while IFS= read -r line; do
  gn=$((gn + 1))
  id=${line%%@@*}; rest=${line#*@@}
  kinds=${rest%%@@*}; rest=${rest#*@@}
  exempt=${rest%%@@*}; rest=${rest#*@@}
  msg=${rest%%@@*}
  regex=${rest#*@@}
  case "$kinds" in
    vt | vc | vm) inc="--include=*.vue --include=*.ts" ;;
    *) inc="--include=*.vue" ;;
  esac
  scan=$DIRS; flag=-r
  if [ "$kinds" = vc ]; then scan="$DIRS $CORE_DIRS"; fi
  if [ "$kinds" = vm ]; then scan=apps/kira-space/frontend/mobile; fi
  set +e
  # shellcheck disable=SC2086
  "$GNU_GREP" $flag -Pzl $inc -e "$PRE$regex" $scan >"$TMP/out" 2>"$TMP/err"
  rc=$?
  set -e
  if [ "$rc" -gt 1 ]; then
    echo "check-ui-primitives: grep failed for $id:" >&2
    cat "$TMP/err" >&2
    exit 2
  fi
  tr '\0' '\n' <"$TMP/out" | while IFS= read -r f; do
    if [ -z "$f" ]; then continue; fi
    case "$f" in packages/theme/src/components/ui/*) continue ;; esac
    skip=0
    if [ -n "$exempt" ]; then
      old_ifs=$IFS; IFS='|'
      for e in $exempt; do
        e=${e%!}
        case "$e" in
          /*) case "$f" in *"$e"*) skip=1; echo "$gn $e" >>"$TMP/used_exempt" ;; esac ;;
          *) case "$f" in "$e" | */"$e") skip=1; echo "$gn $e" >>"$TMP/used_exempt" ;; esac ;;
        esac
      done
      IFS=$old_ifs
    fi
    if [ "$skip" -eq 0 ]; then
      echo "$id $f"
      echo "$id $f@@$msg" >>"$TMP/msgs"
    fi
  done >>"$TMP/hits"
done <"$TMP/guards"
sort -u "$TMP/hits" -o "$TMP/hits"

sed -e '/^#/d' -e 's/[[:space:]]*#.*$//' "$TMP/perm" | sort -u >"$TMP/perm_ids"
mv "$TMP/perm_ids" "$TMP/perm"

sort -u "$TMP/perm" -o "$TMP/perm"

STATUS=0
: >"$TMP/used_perm"
while read -r id f; do
  if grep -qxF "$id $f" "$TMP/perm"; then
    echo "$id $f" >>"$TMP/used_perm"
  else
    awk -F'@@' -v hit="$id $f" -v where="check-ui-primitives: $f: $id" \
      '$1 == hit && !seen[$2]++ { print where " " $2 }' "$TMP/msgs" >&2
    STATUS=1
  fi
done <"$TMP/hits"

sort -u "$TMP/used_perm" -o "$TMP/used_perm"
while read -r id f; do
  if ! grep -qxF "$id $f" "$TMP/used_perm"; then
    echo "check-ui-primitives: stale exemption: $id $f" >&2
    STATUS=1
  fi
done <"$TMP/perm"

gn=0
while IFS= read -r line; do
  gn=$((gn + 1))
  rest=${line#*@@}; rest=${rest#*@@}
  exempt=${rest%%@@*}
  if [ -z "$exempt" ]; then continue; fi
  old_ifs=$IFS; IFS='|'
  for e in $exempt; do
    case "$e" in *!) continue ;; esac
    if ! grep -qxF "$gn $e" "$TMP/used_exempt"; then
      echo "check-ui-primitives: stale built-in exemption: ${line%%@@*} $e" >&2
      STATUS=1
    fi
  done
  IFS=$old_ifs
done <"$TMP/guards"

# Token layer: unlike the rules above, these also scan CSS and components/ui, where
# `shadcn-vue add` writes the registry's classes.
theme_grep() {
  set +e
  "$GNU_GREP" "$@" >"$TMP/token" 2>"$TMP/err"
  rc=$?
  set -e
  if [ "$rc" -gt 1 ]; then
    echo "check-ui-primitives: grep failed:" >&2
    cat "$TMP/err" >&2
    exit 2
  fi
}

theme_report() {
  if [ -s "$TMP/token" ]; then
    echo "check-ui-primitives: $1:" >&2
    cat "$TMP/token" >&2
    STATUS=1
  fi
}

# check_token <regex> <message>
check_token() {
  theme_grep -rnoP --include='*.vue' --include='*.ts' --include='*.css' -e "$1" $DIRS
  theme_report "$2"
}

# One colour, radius and shadow name per value.
COLOR='(?<![-\w])(?:[a-z0-9-]+:)*(?:bg|text|border(?:-[xytrblse])?|ring(?:-offset)?|outline|fill|stroke|divide|from|via|to|shadow|caret|decoration|placeholder)'
END='(?:/\d+)?(?![-\w])'
check_token "${COLOR}-background${END}" 'shadcn colour name, use the -bg equivalent'
check_token "${COLOR}-(?:foreground|card-foreground|popover-foreground|secondary-foreground|accent-foreground)${END}" 'shadcn colour name, use the -fg equivalent'
check_token "${COLOR}-(?:card|popover)${END}" 'shadcn colour name, use the -elevated equivalent'
check_token "${COLOR}-(?:secondary|muted|accent)${END}" 'shadcn colour name, use the -field equivalent'
check_token "${COLOR}-input${END}" 'shadcn colour name, use the -border equivalent'
check_token "${COLOR}-ring${END}" 'shadcn colour name, use the -focus equivalent'
check_token "${COLOR}-destructive${END}" 'shadcn colour name, use the -error equivalent'
ROUNDED='(?<![-\w])(?:[a-z0-9-]+:)*rounded(?:-(?:t|r|b|l|tl|tr|bl|br|ss|se|es|ee))?'
check_token "${ROUNDED}-(?:sm|md|lg|xl)!?(?![-\w])" 'stock radius, use rounded-kira-sm (control), rounded-kira (container) or rounded-full'
check_token '(?<![-\w])(?:[a-z0-9-]+:)*rounded-\[[^\]]*\](?![-\w])' 'arbitrary radius, use rounded-kira-sm, rounded-kira or rounded-full'
check_token 'var\(--radius(-sm|-md|-lg|-xl)?\)' 'var(--radius*) is undefined, use var(--kira-radius*)'
check_token '(?<![-\w])(?:[a-z0-9-]+:)*shadow-(?:sm|md|lg|xl|2xl)(?![-\w])' 'stock shadow, use shadow-kira'

# The one focus ring is the `focus-ring` utility (packages/theme/src/base.css).
check_token "(?<![-\w])(?:focus-visible|focus-within|focus|has-\[[^\s\"']*focus-visible\]):ring-(?:[1-9][0-9]*|focus|error)" 'own focus ring, use focus-ring'
check_token '(?<![-\w])(?:focus-visible|focus-within|focus|group-focus-within):outline-[2-9]' 'own focus outline, use focus-ring'

check_token '(?<![-\w])(?:[a-z0-9-]+:)*(?:group-)?data-(?:horizontal|vertical)(?:/[\w-]+)?:' 'dead orientation selector, reka-ui emits data-[orientation=...]'

theme_grep -rnoP --include='*.vue' -e 'h-control-lg inline-flex items-center gap-1 px-' $DIRS
theme_report 'hand-rolled tab-chip class string'

# Four-value chrome type scale. Comment lines are skipped; base.css keeps 5 data-view sizes.
FONT_HINT='use text-kira-sm/md/lg/xl (data surfaces: text-graph-sm/md/lg)'
BASE_CSS=packages/theme/src/base.css
COMMENT='^[^:]+:[0-9]+:\s*(\*|//|/\*|<!--)'
theme_grep -rnP --include='*.vue' --include='*.ts' --include='*.css' \
  -e '(?<![-\w])text-(?:xs|sm|base|lg|[2-9]?xl|kira-xs|\[(?!#|rgb|hsl|color:|var\()[^\]\s]+\]|\(length:[^)\s]+\))(?![-\w])' $DIRS
"$GNU_GREP" -vP "$COMMENT" "$TMP/token" >"$TMP/font" || true
if [ "$(grep -c "^$BASE_CSS:" "$TMP/font" || true)" = 5 ]; then
  grep -v "^$BASE_CSS:" "$TMP/font" >"$TMP/token" || true
else
  cp "$TMP/font" "$TMP/token"
fi
theme_report "font size off the chrome scale, $FONT_HINT"
theme_grep -rnP --include='*.vue' --include='*.css' \
  -e '(?<![-\w])font-size\s*:(?!\s*var\(--kira-t-(?:sm|md|lg|xl)\)\s*[;}])' $DIRS
"$GNU_GREP" -vP "$COMMENT" "$TMP/token" >"$TMP/font" || true
cp "$TMP/font" "$TMP/token"
theme_report "font-size: off the chrome scale, $FONT_HINT"

theme_grep -rnP --include='*.vue' --include='*.ts' --include='*.css' \
  -e '(?<![\w-])kv:[a-z\[!-]|--kv-|--vscode-|(?<![\w-])kv-[a-z]' packages/theme/src
theme_report 'kv:/--kv-/kv-*/--vscode- layer, use app utilities and --kira-* tokens'

if [ "$STATUS" -ne 0 ]; then
  echo "check-ui-primitives: see git show bd0c224688d9:docs/v2.2/plans/P262-ui-unification.md, P263-ui-unification-2.md §2 and P264-behaviour-unification.md §3.3 and P266-consistency-audit.md §4.4." >&2
else
  echo "check-ui-primitives: every guarded element follows the P262-P266 rules."
fi
exit $STATUS
