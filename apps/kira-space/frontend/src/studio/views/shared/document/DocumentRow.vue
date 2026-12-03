<script setup lang="ts">
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { formatBytes } from '@workbench/behaviour/format';
import TreeTwisty from '@workbench/components/TreeTwisty.vue';
import type { DocumentRowView } from './rows';

// Mongo document row head (five shared data-testids), shared by DocumentView.vue and ConsoleResultGrid.vue; the
// `expanded` state differs per caller (documents persisted and default-expanded; console runtime-only and collapsed).
// `rowScope` names the tab id or console result key `view` resolved against. Not `scope`: that HTML attribute name
// trips Biome's `noHeaderScope`.
defineProps<{
  navProps?: { 'data-nav-key': string; tabindex: number; onFocus: () => void };
  view: DocumentRowView;
  rowScope: string;
  expanded: boolean;
  selected: boolean;
  searchMatch: boolean;
  searchMatchCurrent: boolean;
}>();

const emit = defineEmits<{ toggle: []; select: [] }>();

// The container's list navigation claims Enter and the arrows; Space mirrors a single click. The
// expand-toggle button and the #actions slot's controls stay their own tab stops.
function onHeadKeydown(e: KeyboardEvent): void {
  if (e.key !== ' ') return;
  e.preventDefault();
  emit('select');
}
</script>

<template>
  <div
    class="doc-row flex flex-col"
    :class="{
      'search-match bg-search-match': searchMatch,
      'search-match-current bg-search-match-current': searchMatchCurrent,
    }"
    :data-id="view.id"
  >
    <div
      class="doc-head"
      :class="
        cn(
          rowVariants({ layout: 'tree', selected: expanded }),
          'shrink-0 gap-1.5 px-2',
          selected && 'ring-1 ring-inset ring-select-edge',
        )
      "
      role="option"
      v-bind="navProps"
      :tabindex="navProps?.tabindex ?? 0"
      :aria-selected="selected"
      @click="$emit('select')"
      @keydown="onHeadKeydown"
    >
      <TreeTwisty
        :expanded="expanded"
        has-children
        testid="document-toggle-expand"
        @toggle="$emit('toggle')"
      />
      <span
        class="shrink-0 max-w-56 truncate text-fg text-kira-md font-data"
        data-testid="document-id"
        >{{
          view.idLabel
        }}</span
      >
      <Badge data-testid="document-field-count">{{
        t('studio.documents.row.fieldCount.status', { count: view.fieldCount })
      }}</Badge>
      <Badge data data-testid="document-byte-badge">{{ view.byteLabel }}</Badge>
      <TextTooltip
        v-if="view.isTruncated"
        :text="t('studio.common.cellTruncated.tooltip', { size: formatBytes(64 * 1024) })"
        ><Badge variant="warn" data-testid="document-truncated">{{
          t('studio.common.truncated.status')
        }}</Badge></TextTooltip
      >
      <slot name="actions" />
    </div>
    <slot name="body" />
  </div>
</template>
