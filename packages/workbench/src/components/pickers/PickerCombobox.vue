<script setup lang="ts">
import HighlightedText from '@theme/components/HighlightedText.vue';
import InlineState from '@theme/components/InlineState.vue';
import Spinner from '@theme/components/Spinner.vue';
import { Badge } from '@theme/components/ui/badge';
import {
  Command,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from '@theme/components/ui/command';
import { FieldError } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import { cn } from '@theme/lib/utils';
import { computed, watch } from 'vue';
import { useCappedList } from '../../behaviour/cappedList';
import { rankOptions, sectionize } from '../../lib/optionRank';
import type { PickerGroup, PickerOption, PickerStateProps } from '../../lib/pickerOptions';
import { usePickerRecentsStore } from '../../state/pickerRecents';
import ShowMoreButton from '../ShowMoreButton.vue';

// Internal to `pickers/`: the searchable, capped listbox under ProjectPicker and BranchPicker;
// ranking and capping run here (`ignore-filter`). One rule for every picker: the search is focused
// (`data-dialog-initial`), Esc clears typed text before it closes, and a failed or empty list says
// so.
const props = withDefaults(
  defineProps<
    PickerStateProps & {
      options: readonly PickerOption[];
      groups?: readonly PickerGroup[];
      /** Value of the chosen option; shows the check mark. */
      selected?: string | null;
      searchPlaceholder: string;
      emptyText: string;
      /** Free-entry item for the typed query: its label, and a validation message or null. */
      customLabel?: (query: string) => string;
      validate?: (query: string) => string | null;
      testid: string;
      step?: number;
      listClass?: string;
    }
  >(),
  {
    groups: () => [],
    selected: null,
    customLabel: undefined,
    validate: undefined,
    step: 50,
    listClass: undefined,
  },
);
const emit = defineEmits<{ select: [option: PickerOption]; custom: [text: string] }>();
const search = defineModel<string>('search', { default: '' });
const recents = usePickerRecentsStore();

const folded = computed(() =>
  rankOptions(props.options, props.groups, search.value, {
    current: new Set(props.options.filter((o) => o.current).map((o) => o.value)),
    recent: props.recentKey ? recents.recent(props.recentKey) : [],
  }),
);
const { visible, hiddenCount, showMore, reset } = useCappedList(
  () => folded.value.ordered,
  props.step,
);
const sections = computed(() =>
  sectionize(visible.value, folded.value.grouped ? props.groups : []),
);
watch(search, reset);
const typed = computed(() => search.value.trim());
const customError = computed(() =>
  typed.value === '' || !props.validate ? null : props.validate(typed.value),
);
const showCustom = computed(
  () => props.customLabel !== undefined && typed.value !== '' && !folded.value.exact,
);
const empty = computed(() => sections.value.length === 0 && !showCustom.value);
const emptyLine = computed(() =>
  typed.value === '' ? props.emptyText : t('common.picker.noMatch.empty', { query: typed.value }),
);

function pick(option: PickerOption): void {
  if (option.disabled) return;
  if (props.recentKey) recents.note(props.recentKey, option.value);
  emit('select', option);
}
function pickCustom(): void {
  if (customError.value === null) emit('custom', typed.value);
}
// A typed query clears first; preventDefault keeps the popover or dialog open (Reka's dismiss
// layer ignores a handled Escape).
function onEscape(event: KeyboardEvent): void {
  if (search.value === '') return;
  event.preventDefault();
  search.value = '';
}
const idOf = (o: PickerOption): string => o.testid ?? o.value;
</script>

<template>
  <Command ignore-filter v-model:search="search">
    <div class="relative">
      <CommandInput
        data-dialog-initial
        :placeholder="searchPlaceholder"
        :aria-label="searchPlaceholder"
        :data-testid="`${testid}-search`"
        @keydown.esc="onEscape"
      />
      <Spinner
        v-if="refreshing"
        :size="12"
        class="pointer-events-none absolute top-1/2 right-3 -mt-0.5 -translate-y-1/2"
        :data-testid="`${testid}-refreshing`"
      />
    </div>
    <slot name="top" />
    <div v-if="customError" class="px-2 pt-1">
      <FieldError :data-testid="`${testid}-error`">{{ customError }}</FieldError>
    </div>
    <CommandList :class="cn('max-h-72', listClass)">
      <InlineState v-if="error" kind="error" :data-testid="`${testid}-failed`">{{
        error
      }}</InlineState>
      <CommandGroup v-if="showCustom">
        <CommandItem
          value="__custom"
          :disabled="customError !== null"
          :data-testid="`${testid}-custom`"
          @select="pickCustom"
        >
          <span class="min-w-0 truncate">{{ customLabel?.(typed) }}</span>
        </CommandItem>
      </CommandGroup>
      <CommandGroup
        v-for="section in sections"
        :key="section.id"
        :heading="section.label || undefined"
      >
        <CommandItem
          v-for="r in section.options"
          :key="r.option.value"
          :value="r.option.value"
          :disabled="r.option.disabled"
          :aria-description="r.option.reason"
          :data-kira-tip="r.option.tip"
          :data-checked="r.option.value === selected ? 'true' : 'false'"
          :data-testid="`${testid}-option-${idOf(r.option)}`"
          @select="pick(r.option)"
        >
          <span class="flex min-w-0 flex-1 flex-col">
            <span class="flex min-w-0 items-center gap-2">
              <HighlightedText
                :parts="r.parts"
                mark-class="bg-transparent font-medium text-fg"
                :class="cn('min-w-0 truncate', r.option.dataFont && 'font-data')"
              />
              <Badge v-if="r.option.current" class="ml-1">{{
                t('common.picker.current.label')
              }}</Badge>
              <span
                v-if="r.option.detail"
                class="ml-auto min-w-0 shrink-[2] truncate text-kira-sm text-muted-foreground"
                >{{
                  r.option.detail
                }}</span
              >
            </span>
            <span v-if="r.option.subtitle" class="truncate text-kira-sm text-muted-foreground">{{
              r.option.subtitle
            }}</span>
            <span v-if="r.option.reason" class="text-kira-sm text-muted-foreground">{{
              r.option.reason
            }}</span>
          </span>
        </CommandItem>
      </CommandGroup>
      <InlineState v-if="loading && empty" kind="loading">{{
        t('common.state.loading.loading')
      }}</InlineState>
      <InlineState
        v-else-if="empty && !error && emptyText"
        kind="empty"
        :data-testid="`${testid}-empty`"
        >{{
          emptyLine
        }}</InlineState
      >
      <ShowMoreButton
        :hidden-count="hiddenCount"
        :step="step"
        :data-testid="`${testid}-more`"
        @click="showMore"
      />
    </CommandList>
  </Command>
</template>
