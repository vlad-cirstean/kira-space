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

// Row table behind Params, Headers, urlencoded and form-data. Wrappers supply `rows` and a
// blank-row factory; this owns the trailing-blank-row UX and checkbox column.
const props = withDefaults(
  defineProps<{
    /**
     * A fresh blank row in the wrapper's own shape (headers default `enabled: true`, params have no
     * `enabled`).
     */
    blankRow: () => T;
    /** Renders the checkbox column; off for Params. */
    showEnabled?: boolean;
    namePlaceholder?: string;
    valuePlaceholder?: string;
    /** Prefix of the `-row`/`-name`/`-value`/`-enabled`/`-remove` testids; specs depend on them. */
    testidPrefix: string;
    /** The outer container's testid; wrapper-chosen since the tables pluralize differently. */
    containerTestid?: string;
    /**
     * Renders the value cell as an AutocompleteField with `{{variable}}` support; absent when
     * unwired.
     */
    valueVariableSupport?: VariableSupport;
    /**
     * Renders the name cell as an AutocompleteField over this list with `wholeFieldToken`: the
     * default tokenizer has no `-`. Headers only.
     */
    nameCandidates?: readonly Completion[];
    /**
     * Value vocabulary by row name, composed with `valueVariableSupport.candidates`. Headers only.
     */
    valueCandidatesFor?: (rowName: string) => readonly Completion[];
    /** Filter box text: empty shows every row; case-insensitive substring over name or value. */
    filterQuery?: string;
    /** Renders the description column; off by default, driven by a per-tab toggle. */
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

// Frozen constant: a fresh `[]` per render would change `candidates` identity on every patch.
const EMPTY_CANDIDATES: readonly Completion[] = Object.freeze([]);

// A CSS grid, not flex: per-field `flex` shifted neighbours when a row added an affordance.
const gridTemplateColumns = computed(() => {
  const checkbox = props.showEnabled ? 'auto ' : '';
  const description = props.showDescriptions ? '1.5fr ' : '';
  return `${checkbox}1.2fr 2fr ${description}auto auto`;
});

// `index` is the real write-through position in `rows.value`; the trailing blank row stays last,
// since a filter hiding it would block appending.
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

// Composes with `templateToken`: a bare position outside `{{...}}` still needs
// `valueCandidatesFor`. `from > 0` means inside a reference.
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

// The next row appears below the one just filled, off the fold on long tables. `block: 'nearest'`
// leaves visible rows alone; growth only.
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

// Arrow-key navigation, one container handler. Duplicated: `views/grpcrequest/**` may not import
// `views/httprequest/**` (biome.json). ArrowUp/ArrowDown step rows for one-line cells only.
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
  // AutocompleteField's popup binds ArrowUp/ArrowDown without stopPropagation: this guard stops its
  // selection move from also moving focus.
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
  // Only text inputs participate; selects and buttons keep native arrows.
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
    // No wrap at either end; ArrowDown from the last real row reaches the trailing blank row.
    const targetRow = rows[rowIndex + (e.key === 'ArrowDown' ? 1 : -1)];
    const target = targetRow ? textInputsIn(targetRow)[colIndex] : undefined;
    if (!target) return;
    e.preventDefault();
    const offset = Math.min(el.selectionStart ?? 0, target.value.length);
    target.focus();
    target.setSelectionRange(offset, offset);
    return;
  }

  // ArrowLeft/ArrowRight stay native except at a field edge or with a non-collapsed selection.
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

// The container is not interactive: binds via VueUse, not a raw @keydown.
useEventListener(containerRef, 'keydown', onContainerKeydown);
</script>

<template>
  <!-- flex:1 not height:100%: the parent's only child is not always this (filter row above),
     so a percentage height would overflow. -->
  <div
    ref="containerRef"
    class="flex flex-1 min-h-0 flex-col gap-1 overflow-auto p-1.5"
    :data-testid="containerTestid"
  >
    <!-- A grid: named columns (`gridTemplateColumns`) keep every row's cells the same width. -->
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
        <!-- A name can hold a {{reference}} (`X-{{tenant}}-Id`): gate on vocabulary or variables.
           `token-at` stays `wholeFieldToken`: completion means the whole field is one header
           name. -->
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
      <!-- Plain prose: no autocomplete or variable colouring; hidden unless `showDescriptions`. -->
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
      <!-- Own grid cell: FormDataTable's varying trailing content must not shift columns. -->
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
