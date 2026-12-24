<script setup lang="ts" generic="R extends { key: string }">
import CodiconIcon from '@theme/CodiconIcon.vue';
import EmptyState from '@theme/components/EmptyState.vue';
import { rowIndent, rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import QueryState from '@workbench/components/QueryState.vue';
import VirtualList from '@workbench/components/VirtualList.vue';
import type { Ref } from 'vue';
import { useDockerUiStore } from '../state/dockerUi';

// Shared shell of the image, volume and network lists: query state, empty state, virtual list and
// the selectable row chrome. The `row` slot renders the cells after the icon.
const props = defineProps<{
  query: {
    data: Ref<unknown[] | undefined>;
    isPending: Ref<boolean>;
    isError: Ref<boolean>;
    error: Ref<unknown>;
    refetch: () => unknown;
  };
  rows: R[];
  kind: 'image' | 'volume' | 'network';
  icon: string;
  idOf: (row: R) => string;
  scrollKey: string;
  testid: string;
  emptyTitle: string;
  emptyHint?: string;
}>();

defineSlots<{ row(props: { row: R }): unknown }>();

const ui = useDockerUiStore();

function open(row: R): void {
  ui.select({ kind: props.kind, id: props.idOf(row) });
}

function selected(row: R): boolean {
  return ui.selection?.kind === props.kind && ui.selection.id === props.idOf(row);
}
</script>

<template>
  <QueryState :query="query" :is-empty="() => rows.length === 0">
    <template #empty>
      <EmptyState
        fill
        data-testid="docker-list-empty"
        :icon="icon"
        :title="emptyTitle"
        :description="emptyHint"
      />
    </template>
    <VirtualList
      :rows="rows"
      :keep-scroll-key="scrollKey"
      :testid="testid"
      :select="open"
      :open="open"
    >
      <template #row="{ row, nav }">
        <!-- biome-ignore lint/a11y/useKeyWithClickEvents: Enter comes from useListNavigation on the container. -->
        <div
          :class="
            cn(rowVariants({ layout: 'tree', selected: selected(row) }), 'group/row h-full gap-1.5')
          "
          :style="rowIndent(0)"
          data-testid="docker-row"
          :data-id="idOf(row)"
          role="option"
          :aria-selected="selected(row)"
          :data-selected="selected(row)"
          v-bind="nav"
          :tabindex="nav.tabindex"
          @click="open(row)"
        >
          <CodiconIcon :name="icon" :size="13" class="shrink-0 text-muted-foreground" />
          <slot name="row" :row="row" />
        </div>
      </template>
    </VirtualList>
  </QueryState>
</template>
