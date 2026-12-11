<script setup lang="ts">
import HighlightedText from '@theme/components/HighlightedText.vue';
import {
  CommandDialog,
  CommandInput,
  CommandItem,
  CommandList,
} from '@theme/components/ui/command';
import { wrapSelectionOnType } from '@theme/wrapSelection';
import { computed, ref, watch } from 'vue';
import { rankOptions } from '../lib/optionRank';
import { usePickerRecentsStore } from '../state/pickerRecents';
import { type PaletteCommand, usePaletteStore } from './palette';

// Shared command palette on CommandDialog (reka-ui gives focus trap, restore, Escape, outside
// click); commands come from `providePaletteCommands`. Ranked like every picker: fuzzy label match,
// recent commands first on an empty query, Esc clears typed text before it closes.
defineProps<{ placeholder: string; emptyLabel: string }>();

const paletteStore = usePaletteStore();
const recents = usePickerRecentsStore();
const search = ref('');
watch(
  () => paletteStore.open,
  (open) => {
    if (open) search.value = '';
  },
);

const ranked = computed(() =>
  rankOptions(
    paletteStore.commands.map((c) => ({ value: c.id, label: c.label })),
    [],
    search.value,
    { recent: recents.recent('palette') },
  ),
);

function runCommand(id: string): void {
  const command = paletteStore.commands.find((c) => c.id === id);
  if (!command) return;
  recents.note('palette', id);
  paletteStore.closePalette();
  if (command.movesFocus) pending = command;
  else command.run();
}

// A focus-moving command runs once the dialog has restored (or skipped restoring) focus.
let pending: PaletteCommand | null = null;
function onCloseAutoFocus(event: Event): void {
  if (!pending) return;
  event.preventDefault();
  const command = pending;
  pending = null;
  command.run();
}

function onOpenChange(open: boolean): void {
  if (!open) paletteStore.closePalette();
}

// A typed query clears first; the handled Escape keeps the dialog open.
function onKeydown(event: KeyboardEvent): void {
  wrapSelectionOnType(event);
  if (event.key !== 'Escape' || search.value === '') return;
  event.preventDefault();
  search.value = '';
}
</script>

<template>
  <CommandDialog
    v-model:search="search"
    ignore-filter
    :open="paletteStore.open"
    class="w-105"
    @update:open="onOpenChange"
    @close-auto-focus="onCloseAutoFocus"
  >
    <CommandInput
      data-testid="command-palette-input"
      :placeholder="placeholder"
      @keydown="onKeydown"
    />
    <CommandList class="max-h-72">
      <p
        v-if="ranked.ordered.length === 0"
        class="py-4 text-center text-kira-md text-subtle"
        data-testid="command-palette-empty"
      >
        {{ emptyLabel }}
      </p>
      <CommandItem
        v-for="r in ranked.ordered"
        :key="r.option.value"
        :value="r.option.value"
        class="whitespace-nowrap"
        data-testid="command-palette-item"
        :data-command-id="r.option.value"
        @select="runCommand(r.option.value)"
      >
        <HighlightedText :parts="r.parts" mark-class="bg-transparent font-medium text-fg" />
      </CommandItem>
    </CommandList>
  </CommandDialog>
</template>
