<script setup lang="ts">
/** ARIA combobox: DOM focus stays on the input, so the dropdown and its key handling live here,
 * not in `App.vue`. */
import type { SearchScope } from '@kira/git-core';
import InlineState from '@theme/components/InlineState.vue';
import SearchField from '@theme/components/SearchField.vue';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Popover, PopoverAnchor, PopoverContent } from '@theme/components/ui/popover';
import { t } from '@theme/i18n';
import { useActiveDescendant } from '@workbench/behaviour/activeDescendant';
import SearchOptionToggles from '@workbench/components/SearchOptionToggles.vue';
import { computed, ref, useTemplateRef, watch } from 'vue';
import { SEARCH_LISTBOX_ID } from '../lib/searchListboxId.ts';
import type { SearchOption } from '../lib/searchResultsModel.ts';
import { buildSearchResultsModel } from '../lib/searchResultsModel.ts';
import { useFieldFocus } from '../lib/useFieldFocus.ts';
import type { SearchState } from '../state/search.ts';
import { MIN_TAIL_QUERY_LENGTH } from '../state/search.ts';
import SearchResults from './SearchResults.vue';

const props = defineProps<{ search: SearchState }>();
const emit = defineEmits<{
  (e: 'focusGrid'): void;
  (e: 'select', option: SearchOption): void;
  /** Close (X): `App.vue` owns `closeSearch()` (close, clear, refocus grid). */
  (e: 'close'): void;
}>();

const rootEl = ref<HTMLElement | null>(null);
const searchInputEl = useTemplateRef<{ $el: Element }>('searchInputEl');

const ERROR_ID = 'git-search-error';

/** Hidden in `Refs` scope: it mirrors what `Enter` steps through (commit matches). */
const countLabel = computed(() => {
  if (props.search.compiled.value.kind !== 'ok') return '';
  if (props.search.scope.value === 'refs') return '';
  const { n, exact } = props.search.matchCount.value;
  if (n === 0) return t('common.state.noMatches.empty');
  const position = props.search.activeIndex.value >= 0 ? props.search.activeIndex.value + 1 : 1;
  return t('common.matchPosition.status', { position, total: exact ? String(n) : `${n}+` });
});

const dropdownDismissed = ref(false);

const resultsModel = computed(() =>
  buildSearchResultsModel({
    scope: props.search.scope.value,
    refHits: props.search.refHits.value,
    commitHits: props.search.commitHits.value,
    loaded: props.search.loaded.value,
    loadedRowCount: props.search.loadedRowCount.value,
    tail: props.search.tail.value,
    tailError: props.search.tailError.value,
  }),
);

const dropdownVisible = computed(
  () => props.search.compiled.value.kind === 'ok' && !dropdownDismissed.value,
);

// Exclusive: results need `compiled.kind === 'ok'`.
const popoverOpen = computed(() => !!props.search.error.value || dropdownVisible.value);

function onPopoverOpenChange(value: boolean): void {
  if (value) return;
  // The error is passive and clears on a query change: ignore a reka-driven close while it shows.
  if (props.search.error.value) return;
  dropdownDismissed.value = true;
}

// Clicks inside the popover anchor must not count as "outside", or the portaled content
// double-closes.
function ignoreOwnRow(e: CustomEvent<{ originalEvent: PointerEvent | FocusEvent }>): void {
  const target = e.detail.originalEvent.target as Node | null;
  if (target && rootEl.value?.contains(target)) e.preventDefault();
}

// Enter selects only once an arrow moved the cursor, else it steps commit matches.
const descendant = useActiveDescendant<SearchOption>({
  items: () => resultsModel.value.flatOptions,
  optionId: (option) => option.id,
  onSelect: (option) => selectOption(option),
  when: () => dropdownVisible.value,
});
const highlightedOption = computed<SearchOption | undefined>(
  () => resultsModel.value.flatOptions[descendant.activeIndex.value],
);

/** Shown only when it is the actual reason the tail has not run (not a too-short query or `Refs`
 * scope). */
const showBodySearchAffordance = computed(
  () =>
    props.search.compiled.value.kind === 'ok' &&
    props.search.scope.value !== 'refs' &&
    props.search.text.value.length >= MIN_TAIL_QUERY_LENGTH &&
    props.search.tail.value === undefined &&
    props.search.tailSkippedByExhaustion.value,
);

// A new query reopens a dismissed dropdown and drops the arrow cursor, meaningless once the list
// rebuilds.
watch(
  () => props.search.compiled.value,
  () => {
    dropdownDismissed.value = false;
    descendant.reset();
  },
);

function onHover(option: SearchOption): void {
  descendant.activeIndex.value = resultsModel.value.flatOptions.indexOf(option);
  descendant.navigated.value = true;
}

function selectOption(option: SearchOption): void {
  dropdownDismissed.value = true;
  emit('select', option);
}

/** `RegExp`'s message embeds the compiled source, which changes every keystroke and would
 * re-announce the alert; only the error kind stays. */
const errorText = computed(() => props.search.error.value?.replace(/^\/[\s\S]*\/[a-z]*: /, ''));

function onKeydown(event: KeyboardEvent): void {
  // An IME composition's Enter/Escape commit or cancel the composition, not the search.
  if (event.isComposing || event.keyCode === 229) return;
  if (descendant.onKeydown(event)) return;
  if (event.key === 'Enter') {
    event.preventDefault();
    if (event.shiftKey) props.search.previous();
    else props.search.next();
    return;
  }
  if (event.key === 'Escape') {
    if (dropdownVisible.value) {
      event.preventDefault();
      event.stopPropagation();
      dropdownDismissed.value = true;
      return;
    }
    if (props.search.text.value === '') return; // fall through to App.vue's own Esc chain
    event.preventDefault();
    event.stopPropagation();
    props.search.clear();
    emit('focusGrid');
  }
}

const SCOPE_ITEMS = computed(() => [
  { value: 'both', label: t('git.search.scope.both.option'), testid: 'search-scope-both' },
  { value: 'commits', label: t('common.module.commits.label'), testid: 'search-scope-commits' },
  { value: 'refs', label: t('git.common.refs.label'), testid: 'search-scope-refs' },
]);

function onScopeChange(value: string): void {
  props.search.scope.value = value as SearchScope;
}

const focusInput = useFieldFocus(searchInputEl);
defineExpose({ focusInput });
</script>

<template>
  <Popover :open="popoverOpen" @update:open="onPopoverOpenChange">
    <PopoverAnchor as-child>
      <div ref="rootEl" class="relative flex-1 min-w-0">
        <div class="flex items-center gap-1">
          <div class="min-w-0 flex-1" data-testid="search-input">
            <SearchField
              ref="searchInputEl"
              v-model="search.text.value"
              class="font-data"
              role="combobox"
              tabindex="0"
              aria-haspopup="listbox"
              :aria-expanded="dropdownVisible && resultsModel.sections.length > 0"
              :aria-controls="dropdownVisible ? SEARCH_LISTBOX_ID : undefined"
              :aria-activedescendant="descendant.activeId.value"
              :aria-describedby="search.error.value ? ERROR_ID : undefined"
              :aria-invalid="!!search.error.value"
              @keydown="onKeydown"
            />
          </div>
          <section class="flex gap-0.5" :aria-label="t('git.search.options.aria')">
            <SearchOptionToggles
              v-model:match-case="search.caseSensitive.value"
              v-model:whole-word="search.wholeWord.value"
              v-model:regex="search.regex.value"
              testid-prefix="search-toggle-"
              match-case-testid="search-toggle-case"
            />
          </section>
          <SecondaryTabs
            variant="segmented"
            :aria-label="t('git.search.scope.aria')"
            data-testid="search-scope"
            :model-value="search.scope.value"
            :items="SCOPE_ITEMS"
            @update:model-value="onScopeChange"
          />
          <span
            v-if="countLabel"
            class="px-0.5 text-muted-foreground text-kira-sm whitespace-nowrap tabular-nums"
            data-testid="search-count"
            >{{
              countLabel
            }}</span
          >
          <TooltipIconButton
            icon="close"
            :label="t('common.action.closeSearch.label')"
            data-testid="search-close-button"
            @click="emit('close')"
          />
        </div>
      </div>
    </PopoverAnchor>

    <PopoverContent
      align="start"
      :side-offset="2"
      flush
      class="w-120"
      @open-auto-focus.prevent
      @close-auto-focus.prevent
      @escape-key-down="(e) => e.preventDefault()"
      @interact-outside="ignoreOwnRow"
      @focus-outside="ignoreOwnRow"
    >
      <InlineState v-if="search.error.value" :id="ERROR_ID" kind="error" data-testid="search-error">
        {{ errorText }}
      </InlineState>
      <SearchResults
        v-else
        :model="resultsModel"
        :highlighted-id="highlightedOption?.id"
        :searching="search.searching.value"
        :tail-stale="search.tailStale.value"
        :show-body-search-affordance="showBodySearchAffordance"
        :host="search.host.value"
        @select="selectOption"
        @hover="onHover"
        @run-body-search="search.runBodySearch()"
      />
    </PopoverContent>
  </Popover>
</template>
