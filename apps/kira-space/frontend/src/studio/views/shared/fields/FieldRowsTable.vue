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

// Row table behind Params, Headers, urlencoded and form-data. Wrappers supply `rows` (non-trailing) and a blank-row factory and keep their own
// write semantics; this owns the trailing-blank-row UX, the checkbox column and the always-disabled trailing remove button.
const props = withDefaults(
  defineProps<{
    /** A fresh blank row in each wrapper's own shape (headers default `enabled: true`, params carry no `enabled`),
     * so it cannot be derived generically. */
    blankRow: () => T;
    /** Renders the checkbox column. Off for Params (no disabled query params). */
    showEnabled?: boolean;
    namePlaceholder?: string;
    valuePlaceholder?: string;
    /** Prefix of the `-row` / `-name` / `-value` / `-enabled` / `-remove` testids; existing specs depend on them. */
    testidPrefix: string;
    /** The outer container's testid (e.g. `http-headers-table`); wrapper-chosen since the two tables pluralize their prefix differently. */
    containerTestid?: string;
    /** Renders the value cell as an AutocompleteField with `{{variable}}` colouring/hover/completion instead of a TextField;
     * absent when unwired (form-data wires its own). */
    valueVariableSupport?: VariableSupport;
    /** Renders the name cell as an AutocompleteField over this list with `wholeFieldToken` (the default tokenizer has
     *  no `-`: `Content-T` would tokenize as `T`). Headers table only. */
    nameCandidates?: readonly Completion[];
    /** Value vocabulary by row name, composed with `valueVariableSupport.candidates` (a header value is often `Bearer {{token}}`).
     * Headers table only. */
    valueCandidatesFor?: (rowName: string) => readonly Completion[];
    /** Filter box text: absent/empty shows every row; a case-insensitive substring test over name-or-value
     * (user content, never a secret's plaintext). */
    filterQuery?: string;
    /** Renders the description column; off by default (a fourth column in a tight row is unusable without descriptions).
     * Driven by a per-tab toggle at the call site. */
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

// A frozen module constant: a fresh `[]` per render would change `candidates` identity on every patch.
const EMPTY_CANDIDATES: readonly Completion[] = Object.freeze([]);

// A CSS grid, not flex items: per-field `flex` shifted neighbours when a secret/file row added an affordance.
const gridTemplateColumns = computed(() => {
  const checkbox = props.showEnabled ? 'auto ' : '';
  const description = props.showDescriptions ? '1.5fr ' : '';
  return `${checkbox}1.2fr 2fr ${description}auto auto`;
});

// `index` is the row's real write-through position in `rows.value`, never its position in `displayRows`. The trailing blank row is
// appended last (`index: rows.value.length`): hiding it under a filter would make a filtered table un-appendable.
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

// Composes with `templateToken`: a bare position outside `{{...}}` still needs `valueCandidatesFor` (`Bearer `, `application/json`).
// `from > 0` means inside a reference (`from` is at least 2 there; `wholeFieldToken`'s is 0).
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

// The trailing blank row is the add affordance, so the next row appears BELOW the one just filled, off the fold on a long table.
// `block: 'nearest'` never moves an already visible row. Growth only: a removal must leave the viewport alone.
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

// Arrow-key navigation, one container handler. Duplicated: `views/grpcrequest/**` may not import `views/httprequest/**` (biome.json).
// Column is positional among text inputs; ArrowUp/ArrowDown step rows for one-line cells only.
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
  // Only text inputs participate (this excludes just the checkbox column); selects and buttons keep native arrows.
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
    // No wrap at either end; the trailing blank row is a normal target, so ArrowDown from the last real row reaches it as a click would.
    const targetRow = rows[rowIndex + (e.key === 'ArrowDown' ? 1 : -1)];
    const target = targetRow ? textInputsIn(targetRow)[colIndex] : undefined;
    if (!target) return;
    e.preventDefault();
    const offset = Math.min(el.selectionStart ?? 0, target.value.length);
    target.focus();
    target.setSelectionRange(offset, offset);
    return;
  }

  // ArrowLeft/ArrowRight are native everywhere except a field edge; a non-collapsed selection is left to the browser.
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
  <!-- flex:1 rather than height:100%: not always its flex-column parent's only child (the filter row, when open, is a sibling above),
     so a percentage height would overflow. -->
  <div
    ref="containerRef"
    class="flex flex-1 min-h-0 flex-col gap-1 overflow-auto p-1.5"
    :data-testid="containerTestid"
  >
    <!-- A grid, not independent flex items: named columns (`gridTemplateColumns`) keep every row's cells the same width. -->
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
        <!-- A name can hold a {{reference}} (`X-{{tenant}}-Id`): gate on name vocabulary or variable support, so params/form-data names still highlight.
           `token-at` stays `wholeFieldToken`: completion means the whole field is one header name. -->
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
      <!-- Plain prose, not a value: no autocomplete or {{variable}} colouring; hidden unless `showDescriptions`. -->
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
      <!-- Own grid cell: FormDataTable's trailing content (kind select, Choose-file/caption/remove) varies per row and must not shift the column count. -->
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
