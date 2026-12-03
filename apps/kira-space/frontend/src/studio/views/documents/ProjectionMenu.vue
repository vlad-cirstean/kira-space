<script setup lang="ts">
import type { Caps } from '@shared/caps';
import CodiconIcon from '@theme/CodiconIcon.vue';
import InlineState from '@theme/components/InlineState.vue';
import { Button } from '@theme/components/ui/button';
import { Checkbox } from '@theme/components/ui/checkbox';
import { Label } from '@theme/components/ui/label';
import { PopoverBar, PopoverList } from '@theme/components/ui/popover';
import { Separator } from '@theme/components/ui/separator';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { rowVariants } from '@theme/lib/rowVariants';
import { onUnmounted, ref } from 'vue';
import { useTabsStore } from '../../../state/tabs';
import { fieldNamesOnPage } from './page';
import { nextDocumentProjectionOnClose } from './projection';
import { useDocumentViewStore } from './state';

// Same UI as views/grid/ColumnsMenu.vue, but a collection has no catalog: candidates are `fieldNamesOnPage()`, the loaded page's top-level field names, shared with the DocumentView.vue badge.
const props = defineProps<{ tabId: string; caps: Caps | null }>();
const documentViewStore = useDocumentViewStore();

// A snapshot, not a computed: the checkbox list must not reshuffle if a background refresh lands while open.
const fieldNames = fieldNamesOnPage(props.tabId);

function currentProjection(): string[] | null {
  return useTabsStore().findDocumentTab(props.tabId)?.state.projection ?? null;
}

// Projection at open, apart from `selected`, so an untouched close tells "nothing changed" from "chose the same fields All would" (see onUnmounted).
// fieldNames comes from the already projected page, so it can equal the active projection without meaning everything.
const initialProjection = currentProjection();
const initialSelected = new Set(initialProjection ?? fieldNames);
const selected = ref<Set<string>>(new Set(initialSelected));

// "everything" means an explicit All press only, never `selected` matching fieldNames.length by coincidence; a toggle or None is never everything.
let explicitAll = false;

function toggle(name: string): void {
  explicitAll = false;
  if (selected.value.has(name)) selected.value.delete(name);
  else selected.value.add(name);
}
function selectAll(): void {
  explicitAll = true;
  selected.value = new Set(fieldNames);
}
function selectNone(): void {
  explicitAll = false;
  selected.value = new Set();
}

// Commits on unmount, preserving the close-commits-selection contract: the Popover unmounts content on every close reason (outside click, Escape, toggle button).
onUnmounted(() => {
  const next = nextDocumentProjectionOnClose(
    selected.value,
    initialSelected,
    fieldNames.length,
    explicitAll,
  );
  if (next === undefined) return;
  documentViewStore.setProjection(props.tabId, next);
});
</script>

<template>
  <div class="max-h-80 flex flex-col">
    <PopoverBar>
      <Button
        variant="toolbar"
        size="kira"
        data-testid="document-projection-select-all"
        @click="selectAll"
        ><CodiconIcon name="check-all" :size="13" />{{ t('common.state.all.option') }}</Button
      >
      <Button
        variant="toolbar"
        size="kira"
        data-testid="document-projection-select-none"
        @click="selectNone"
        ><CodiconIcon :name="ICON.clearAll" :size="13" />{{ t('common.state.none.option') }}</Button
      >
    </PopoverBar>
    <InlineState v-if="fieldNames.length === 0" kind="empty">{{
      t('studio.documents.projection.empty')
    }}</InlineState>
    <PopoverList v-else class="overflow-y-auto">
      <Label v-for="name in fieldNames" :key="name" :class="rowVariants()">
        <Checkbox
          :model-value="selected.has(name)"
          data-testid="document-projection-menu-item"
          @update:model-value="toggle(name)"
        />
        {{ name }}
      </Label>
    </PopoverList>
    <Separator class="my-1" />
    <div
      class="px-1.5 pb-1.5 text-kira-sm text-subtle"
      data-testid="document-projection-menu-footer"
    >
      {{
        t(
          caps?.projection
            ? 'studio.documents.projection.footerServer.hint'
            : 'studio.documents.projection.footerClient.hint',
        )
      }}
    </div>
  </div>
</template>
