<script setup lang="ts">
import { rowIndent } from '@theme/lib/rowVariants';
import TreeTwisty from '@workbench/components/TreeTwisty.vue';
import VirtualList from '@workbench/components/VirtualList.vue';
import { computed, ref } from 'vue';

// A tree over `VirtualList`'s tree option, rows marked as `kira_ui`'s tree marks them.
interface Node {
  key: string;
  label: string;
  disabled?: boolean;
  children?: readonly Node[];
}
interface Row {
  key: string;
  label: string;
  depth: number;
  hasChildren: boolean;
}

const props = defineProps<{
  testid: string;
  nodes: readonly Node[];
  open: readonly string[];
  selected?: string;
  rowHeight: number;
}>();

const expanded = ref(new Set(props.open));
const selectedKey = ref<string | null>(props.selected ?? null);
const active = ref<string | null>(null);

const rows = computed<Row[]>(() => {
  const out: Row[] = [];
  const walk = (nodes: readonly Node[], depth: number) => {
    for (const node of nodes) {
      out.push({
        key: node.key,
        label: node.label,
        depth,
        hasChildren: (node.children?.length ?? 0) > 0,
      });
      if (node.children?.length && expanded.value.has(node.key)) walk(node.children, depth + 1);
    }
  };
  walk(props.nodes, 0);
  return out;
});

const set = (key: string, on: boolean) => {
  const next = new Set(expanded.value);
  if (on) next.add(key);
  else next.delete(key);
  expanded.value = next;
};
</script>

<template>
  <VirtualList
    v-model:active-key="active"
    :testid="testid"
    class="h-full"
    :rows="rows"
    :row-height="rowHeight"
    :select="(row) => (selectedKey = row.key)"
    :tree="{
      depth: (row) => row.depth,
      isExpanded: (row) => expanded.has(row.key),
      hasChildren: (row) => row.hasChildren,
      expand: (row) => set(row.key, true),
      collapse: (row) => set(row.key, false),
    }"
  >
    <template #row="{ row, nav }">
      <div
        v-bind="nav"
        :data-testid="`${testid}-row`"
        :data-key="row.key"
        :data-depth="row.depth"
        :data-selected="selectedKey === row.key"
        :aria-expanded="row.hasChildren ? expanded.has(row.key) : undefined"
        role="treeitem"
        class="flex h-full items-center gap-1"
        :style="rowIndent(row.depth)"
        :tabindex="nav.tabindex"
        @click="selectedKey = row.key"
        @keydown.space.prevent="selectedKey = row.key"
      >
        <TreeTwisty
          :expanded="expanded.has(row.key)"
          :has-children="row.hasChildren"
          @toggle="set(row.key, !expanded.has(row.key))"
        />
        <span data-testid="tree-label">{{ row.label }}</span>
      </div>
    </template>
  </VirtualList>
</template>
