<script setup lang="ts">
import { rowIndent } from '@theme/lib/rowVariants';
import TreeTwisty from '@workbench/components/TreeTwisty.vue';
import { wheelToHorizontal } from '@workbench/lib/wheelScroll';
import { computed, ref } from 'vue';
import { useDocumentRowsStore } from './rows';

// Flat indented key/value lines out of visibleLines(): no CodeMirror, no per-node component recursion, so DOM cost is linear in what is on screen.
const props = defineProps<{ tabId: string; row: number }>();
const emit = defineEmits<{ togglePath: [path: string] }>();

const documentRowsStore = useDocumentRowsStore();

const lines = computed(() => {
  void documentRowsStore.rowsVersion.n;
  return documentRowsStore.visibleLines(props.tabId, props.row);
});

// Long scalars scroll sideways, not wrap: `rowHeight()` is exact (one LINE_H per node) and wrapping would break VirtualList's prefix sum.
// Chrome-less scrolling plus a wheel handler (TabStrip.vue idiom): a plain wheel is vertical only.
const treeRef = ref<HTMLElement | null>(null);
function onWheel(e: WheelEvent): void {
  if (wheelToHorizontal(treeRef.value, e)) e.preventDefault();
}

// 'bson' (a shell constructor call like ObjectId(...), or a canonical-EJSON fallback) reuses --kira-syntax-function, the hue CodeMirror gives a function-call name.
const TOKEN_CLASS: Record<'string' | 'number' | 'keyword' | 'bson', string> = {
  string: 'text-syntax-string',
  number: 'text-syntax-number',
  keyword: 'text-syntax-keyword',
  bson: 'text-syntax-function',
};
</script>

<template>
  <!-- Chrome-less horizontal scrolling (TabStrip.vue idiom), zero vertical space so rowHeight()'s exact LINE_H accounting (rows.ts) is untouched. -->
  <div
    class="overflow-x-auto overflow-y-hidden text-kira-sm font-data scrollbar-none py-1"
    data-testid="document-tree"
    ref="treeRef"
    @wheel="onWheel"
  >
    <!-- A line only as wide as its content grows scrollWidth past the panel: a plain 100% width would clip instead of scrolling. -->
    <div
      v-for="line in lines"
      :key="line.node.path"
      class="flex items-center whitespace-nowrap w-max min-w-full gap-0.5 pr-2 h-4.5"
      :style="rowIndent(line.depth)"
      data-testid="document-tree-line"
      :data-path="line.node.path"
      :data-depth="line.depth"
    >
      <TreeTwisty
        v-if="line.expandable"
        :expanded="line.expanded"
        has-children
        testid="document-tree-twisty"
        @toggle="emit('togglePath', line.node.path)"
      />
      <span v-else class="shrink-0 w-3.5"></span>
      <span v-if="line.node.key !== ''" class="shrink-0 text-syntax-property"
        >{{ line.node.key }}:</span
      >
      <!-- Not clipped: max-content width lets this grow past the panel, reachable by scrolling sideways. -->
      <span
        v-if="line.node.kind === 'scalar'"
        class="shrink-0"
        :class="TOKEN_CLASS[line.node.token]"
        data-testid="document-tree-value"
        >{{
          line.node.text
        }}</span
      >
      <span v-else class="shrink-0 text-muted-foreground" data-testid="document-tree-summary">{{
        line.node.summary
      }}</span>
    </div>
  </div>
</template>
