<script
  setup
  lang="ts"
  generic="T extends { name: string; value: string; enabled?: boolean; description?: string }"
>
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Checkbox } from '@theme/components/ui/checkbox';
import { InputGroup, InputGroupTextarea } from '@theme/components/ui/input-group';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { useEventListener } from '@vueuse/core';
import { revealElement } from '@workbench/behaviour/focus';
import { matchesQuery } from '@workbench/behaviour/match';
import AutocompleteField from '@workbench/components/AutocompleteField.vue';
import type { Completion } from '@workbench/editor/fieldCompletion';
import { templateToken, wholeFieldToken } from '@workbench/editor/fieldCompletion';
import { computed, nextTick, ref, watch } from 'vue';
import type { VariableSupport } from '../../../api/state/variableCompletion';

// The one row table behind Params, Headers, urlencoded and form-data. Each wrapper keeps its own write
// semantics (headers/urlencoded write their array; Params writes back through the URL) and supplies
// `rows` (the real, non-trailing rows) plus a blank-row factory; this component owns the trailing-blank-row
// UX, the optional checkbox column and the always-disabled remove button on the trailing row.
const props = withDefaults(
  defineProps<{
    /** A fresh blank row — each wrapper's own row shape (headers default `enabled: true`, params
     *  carry no `enabled` at all), so this can't be derived generically. */
    blankRow: () => T;
    /** Renders the checkbox column. Off for Params (no disabled query params). */
    showEnabled?: boolean;
    namePlaceholder?: string;
    valuePlaceholder?: string;
    /** `${testidPrefix}-row` / `-name` / `-value` / `-enabled` / `-remove`: must keep the exact testids
     *  the pre-extraction tables used. */
    testidPrefix: string;
    /** The outer container's own testid (e.g. `http-headers-table`) — kept at the wrapper's
     *  discretion since the two existing tables pluralize their prefix differently. */
    containerTestid?: string;
    /** When present, the default value cell renders as an AutocompleteField wired for
     *  `{{variable}}` colouring/hover/completion instead of a plain TextField — absent for any
     *  caller that has not been wired (form-data's own slot wires this itself, since it
     *  overrides the `value` slot entirely). */
    valueVariableSupport?: VariableSupport;
    /** When present, the name cell renders as an AutocompleteField over this
     *  list, using `wholeFieldToken` (the default word-run tokenizer has no `-`, so typing
     *  `Content-T` would tokenize as just `T` and accepting a suggestion would produce
     *  `Content-Content-Type`). Absent for every caller but the headers table. */
    nameCandidates?: readonly Completion[];
    /** The value cell's own vocabulary as a function of this row's name — composed with,
     *  not replacing, valueVariableSupport.candidates (a header value is very often
     *  `Bearer {{token}}`, which needs both lists live at once). Absent for every caller but the
     *  headers table. */
    valueCandidatesFor?: (rowName: string) => readonly Completion[];
    /** The toolbar's filter box text: absent/empty shows every row. A case-insensitive substring test
     *  over name-or-value (user-authored content, never a secret's plaintext). */
    filterQuery?: string;
    /** Renders the description column; off by default (a fourth column in a tight row is unusable for
     *  rows with no description). Driven by a per-tab toggle at the call site. */
    showDescriptions?: boolean;
  }>(),
  {
    showEnabled: false,
    namePlaceholder: 'key',
    valuePlaceholder: 'value',
    showDescriptions: false,
  },
);

const rows = defineModel<T[]>('rows', { required: true });

// A frozen module constant, not an inline `[]`: a fresh literal per render would change `candidates`'
// identity on every patch.
const EMPTY_CANDIDATES: readonly Completion[] = Object.freeze([]);

// A CSS grid, not independent flex items: with per-field `flex` values, a secret/file row's extra
// affordance shifted its neighbours and columns never lined up. `showEnabled`/`showDescriptions` are
// fixed per table, so the column count is a property of the table; the trailing slot genuinely varies
// per row and sits in its own single grid cell.
const gridTemplateColumns = computed(() => {
  const checkbox = props.showEnabled ? 'auto ' : '';
  const description = props.showDescriptions ? '1.5fr ' : '';
  return `${checkbox}1.2fr 2fr ${description}auto auto`;
});

// `index` is the row's real write-through position in `rows.value`, carried through filtering, never
// the position in `displayRows`. The trailing blank row is appended last at `index: rows.value.length`:
// it is the add affordance, and hiding it under a filter would make a filtered table un-appendable.
interface DisplayEntry {
  row: T;
  index: number;
}

const displayRows = computed<DisplayEntry[]>(() => {
  const q = props.filterQuery ?? '';
  const filtered = rows.value
    .map((row, index) => ({ row, index }))
    .filter(({ row }) => matchesQuery(row.name, q) || matchesQuery(row.value, q));
  return [...filtered, { row: props.blankRow(), index: rows.value.length }];
});

// Composes with `templateToken`: a bare position (outside any `{{…}}`) still needs
// `valueCandidatesFor`'s vocabulary (`Bearer `, `application/json`), which `templateToken` returns null
// for. Its `from` is at least 2 inside a reference and `wholeFieldToken`'s is always 0, so `from > 0`
// is an exact "inside a reference" test.
function headerValueToken(
  text: string,
  caret: number,
): { from: number; to: number; word: string } | null {
  return templateToken(text, caret) ?? wholeFieldToken(text, caret);
}

function rowValueCandidates(
  row: T,
): (ctx: { text: string; from: number; word: string }) => readonly Completion[] {
  return (ctx) => {
    const variableCandidates = props.valueVariableSupport?.candidates(ctx) ?? [];
    if (ctx.from > 0) return variableCandidates; // inside {{…}} — the reference source owns this
    return [...(props.valueCandidatesFor?.(row.name) ?? []), ...variableCandidates];
  };
}

function updateField(index: number, field: 'name' | 'value' | 'description', value: string): void {
  const next = [...rows.value];
  if (index === next.length) next.push(props.blankRow());
  next[index] = { ...next[index], [field]: value };
  rows.value = next;
}

function toggleEnabled(index: number): void {
  if (index >= rows.value.length) return;
  const next = [...rows.value];
  next[index] = { ...next[index], enabled: !next[index].enabled };
  rows.value = next;
}

function removeRow(index: number): void {
  rows.value = rows.value.filter((_, i) => i !== index);
}

// The trailing blank row is the add affordance, so the row a user needs next appears BELOW the one
// just filled, off the fold on a long table. `block: 'nearest'` never moves the viewport when the row is
// already visible. Growth only: a removal must leave the viewport alone.
const containerRef = ref<HTMLElement | null>(null);
watch(
  () => rows.value.length,
  (next, prev) => {
    if (next <= prev) return;
    void nextTick().then(() => {
      const last = containerRef.value?.querySelector('.field-row:last-child');
      if (last) revealElement(last);
    });
  },
);

// Arrow-key navigation across rows, one container-level handler. Not a shared module:
// `views/grpcrequest/**` may not import `views/httprequest/**` (biome.json), MetadataTable.vue is its
// literal copy of this table, and the handler is small enough that duplicating it costs less than the
// coupling.
//
// Column identity is positional among a row's *text* inputs: `input:not([type=checkbox])` excludes the
// enabled checkbox, so form-data's extra content-type field in the trailing slot does not shift the
// mapping (navigation into it does nothing, rather than landing on the wrong field). `, textarea`
// covers a `grow` cell. ArrowUp/ArrowDown steps rows for one-line cells only: a value with a newline
// or a soft-wrapped one keeps native line movement.
function textInputsIn(row: Element): (HTMLInputElement | HTMLTextAreaElement)[] {
  return Array.from(
    row.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>(
      'input:not([type=checkbox]), textarea',
    ),
  );
}

function isSingleLine(el: HTMLInputElement | HTMLTextAreaElement): boolean {
  if (el instanceof HTMLInputElement) return true;
  if (el.value.includes('\n')) return false;
  return el.scrollHeight < 1.5 * Number.parseFloat(getComputedStyle(el).lineHeight);
}

function onContainerKeydown(e: KeyboardEvent): void {
  // AutocompleteField's popup binds ArrowUp/ArrowDown with preventDefault and no stopPropagation: this
  // guard stops the popup's selection move from also moving focus to another row.
  if (e.defaultPrevented) return;
  if (
    e.key !== 'ArrowDown' &&
    e.key !== 'ArrowUp' &&
    e.key !== 'ArrowLeft' &&
    e.key !== 'ArrowRight'
  ) {
    return;
  }
  const el = e.target;
  // Only real text inputs participate — a native select (form-data's kind picker) or a <button>
  // (Choose file, Remove) stays Tab-reachable and keeps its own native arrow behaviour untouched.
  // `.type` exists on both element types (a textarea's own is always the constant 'textarea'),
  // so this one check still excludes only the enabled-checkbox column.
  if (
    !(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) ||
    el.type === 'checkbox'
  )
    return;

  const row = el.closest<HTMLElement>('.field-row');
  const container = row?.parentElement;
  if (!row || !container) return;
  const rows = Array.from(container.children).filter(
    (child): child is HTMLElement =>
      child instanceof HTMLElement && child.classList.contains('field-row'),
  );
  const rowIndex = rows.indexOf(row);
  const inputsInRow = textInputsIn(row);
  const colIndex = inputsInRow.indexOf(el);
  if (colIndex === -1) return;

  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    if (!isSingleLine(el)) return;
    // No wrap at either end — the trailing blank row is itself a normal target, so ArrowDown from
    // the last real row reaches it exactly as a click would.
    const targetRow = rows[rowIndex + (e.key === 'ArrowDown' ? 1 : -1)];
    const target = targetRow ? textInputsIn(targetRow)[colIndex] : undefined;
    if (!target) return;
    e.preventDefault();
    const offset = Math.min(el.selectionStart ?? 0, target.value.length);
    target.focus();
    target.setSelectionRange(offset, offset);
    return;
  }

  // ArrowLeft/ArrowRight: native everywhere except a field edge — a real (non-collapsed) selection
  // is left to the browser's own left/right-collapses-selection behaviour.
  const start = el.selectionStart;
  const end = el.selectionEnd;
  if (start === null || end === null || start !== end) return;
  if (e.key === 'ArrowRight' && start === el.value.length) {
    const target = inputsInRow[colIndex + 1];
    if (!target) return;
    e.preventDefault();
    target.focus();
    target.setSelectionRange(0, 0);
  } else if (e.key === 'ArrowLeft' && start === 0) {
    const target = inputsInRow[colIndex - 1];
    if (!target) return;
    e.preventDefault();
    target.focus();
    target.setSelectionRange(target.value.length, target.value.length);
  }
}

// The container is not interactive: binds via VueUse instead of a raw @keydown.
useEventListener(containerRef, 'keydown', onContainerKeydown);
</script>

<template>
  <!-- flex:1 rather than height:100%: this is not always its flex-column parent's only child (the
       filter row, when open, is a sibling above), and a percentage height would overflow past it. -->
  <div
    ref="containerRef"
    class="flex flex-1 min-h-0 flex-col gap-1 overflow-auto p-1.5"
    :data-testid="containerTestid"
  >
    <!-- A grid, not independent flex items: named columns (`gridTemplateColumns`) keep every row's
         name/value/trailing/remove cells the same width whatever an individual row renders. -->
    <div
      v-for="entry in displayRows"
      :key="entry.index"
      class="field-row grid items-center gap-1"
      :style="{ gridTemplateColumns }"
      :data-testid="`${testidPrefix}-row`"
    >
      <Checkbox
        v-if="showEnabled"
        :aria-label="t('studio.keyValue.enabled.aria')"
        :model-value="!!entry.row.enabled"
        :disabled="entry.index >= rows.length"
        :data-testid="`${testidPrefix}-enabled`"
        @update:model-value="toggleEnabled(entry.index)"
      />
      <div class="min-w-0">
        <!-- A name can hold a {{reference}} as a value can (`X-{{tenant}}-Id`). The gate is "a name
             vocabulary or variable support", so a params/form-data name (no vocabulary) still gets the
             highlight and resolved-value hover. `token-at` stays `wholeFieldToken`: completion means
             "the whole field is one header name", independent of `range-highlights`/`hover-at`. -->
        <AutocompleteField
          :aria-label="t('common.field.name.label')"
          v-if="nameCandidates || valueVariableSupport"
          grow
          class="w-full"
          :model-value="entry.row.name"
          :placeholder="namePlaceholder"
          :data-testid="`${testidPrefix}-name`"
          :candidates="nameCandidates ?? EMPTY_CANDIDATES"
          :token-at="wholeFieldToken"
          :range-highlights="valueVariableSupport?.rangeHighlights"
          :hover-at="valueVariableSupport?.hoverAt"
          @update:model-value="updateField(entry.index, 'name', $event)"
        />
        <InputGroup v-else>
          <InputGroupTextarea
            :aria-label="t('common.field.name.label')"
            :model-value="entry.row.name"
            :placeholder="namePlaceholder"
            :data-testid="`${testidPrefix}-name`"
            rows="1"
            @update:model-value="updateField(entry.index, 'name', String($event))"
          />
        </InputGroup>
      </div>
      <slot
        name="value"
        :row="entry.row"
        :index="entry.index"
        :is-trailing="entry.index >= rows.length"
        :update="(v: string) => updateField(entry.index, 'value', v)"
      >
        <div class="min-w-0">
          <AutocompleteField
            :aria-label="t('common.field.value.label')"
            v-if="valueVariableSupport"
            grow
            class="w-full"
            :model-value="entry.row.value"
            :placeholder="valuePlaceholder"
            :data-testid="`${testidPrefix}-value`"
            :candidates="
              valueCandidatesFor ? rowValueCandidates(entry.row) : valueVariableSupport.candidates
            "
            :token-at="valueCandidatesFor ? headerValueToken : templateToken"
            :range-highlights="valueVariableSupport.rangeHighlights"
            :hover-at="valueVariableSupport.hoverAt"
            @update:model-value="updateField(entry.index, 'value', $event)"
          />
          <InputGroup v-else>
            <InputGroupTextarea
              :aria-label="t('common.field.value.label')"
              :model-value="entry.row.value"
              :placeholder="valuePlaceholder"
              :data-testid="`${testidPrefix}-value`"
              rows="1"
              @update:model-value="updateField(entry.index, 'value', String($event))"
            />
          </InputGroup>
        </div>
      </slot>
      <!-- Plain prose about the field, not a value: no autocomplete or {{variable}} colouring. Behind
           `showDescriptions` so a table with no descriptions does not pay a fourth column. -->
      <div v-if="showDescriptions" class="min-w-0">
        <InputGroup>
          <InputGroupTextarea
            :aria-label="t('common.field.description.label')"
            :model-value="entry.row.description ?? ''"
            :placeholder="t('common.field.description.label')"
            :data-testid="`${testidPrefix}-description`"
            rows="1"
            @update:model-value="updateField(entry.index, 'description', String($event))"
          />
        </InputGroup>
      </div>
      <!-- Wrapped in its own single grid cell — FormDataTable's own trailing content
           (kind select, plus a conditional Choose-file button/caption/remove) varies row to row,
           unlike showEnabled above, so it needs one stable cell to vary *inside* rather than
           shifting the grid's own column count. -->
      <div class="flex min-w-0 items-center gap-1">
        <slot
          name="trailing"
          :row="entry.row"
          :index="entry.index"
          :is-trailing="entry.index >= rows.length"
        />
      </div>
      <TooltipIconButton
        :icon="ICON.close"
        :label="t('common.action.remove.label')"
        :data-testid="`${testidPrefix}-remove`"
        :disabled-trigger="entry.index >= rows.length"
        :disabled="entry.index >= rows.length"
        @click="removeRow(entry.index)"
      />
    </div>
  </div>
</template>
