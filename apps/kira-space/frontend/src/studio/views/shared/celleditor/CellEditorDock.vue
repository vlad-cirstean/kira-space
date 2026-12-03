<script setup lang="ts">
import { ResizeHandle } from '@theme/components/ui/resizable';
import { useLiveSize } from '@theme/components/ui/resizable/useLiveSize';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { useLayoutStore } from '../../../../state/layout';
import { useCellSelectionStore } from '../../../state/cellSelection';
import CellEditorView from './CellEditorView.vue';

const cellSelectionStore = useCellSelectionStore();
const layoutStore = useLayoutStore();

// One dock per tab, torn down with it. `readOnly`: the mounting view has no write path at all (query console); a cell
// individually uneditable stays governed by `readOnlyReasonFor`.
const props = withDefaults(defineProps<{ tabId: string; readonly?: boolean }>(), {
  readonly: false,
});

const emit = defineEmits<{ ready: [] }>();
const cell = computed(() => cellSelectionStore.selectedCellFor(props.tabId));
const pane = useLiveSize(
  () => layoutStore.panel.cellEditor.height,
  (height) => layoutStore.setCellEditorHeight(height),
);
</script>

<template>
  <!-- Handle and panel are siblings in the mounting view's flex column: the view puts this below its
       `flex-1` body. The height lives in the layout store, one place for every mounting view. -->
  <template v-if="cell">
    <ResizeHandle
      class="cell-splitter"
      :label="t('studio.cellEditor.resize.aria')"
      axis="y"
      direction="reverse"
      line
      :min="120"
      :max="480"
      v-bind="pane.bind"
    />
    <div
      class="min-h-0 overflow-hidden bg-bg"
      data-testid="cell-editor"
      :data-tab-id="tabId"
      :style="{ flex: `0 1 ${pane.size.value}px` }"
    >
      <CellEditorView :cell="cell" :readonly="readonly" @ready="emit('ready')" />
    </div>
  </template>
</template>
