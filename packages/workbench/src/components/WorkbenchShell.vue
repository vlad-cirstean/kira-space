<script setup lang="ts">
// The dock stays a flex sibling, never nested in a split group: nested reka groups hung the render
// process. Handles emit on release.
import { ResizeHandle } from '@theme/components/ui/resizable';
import { t } from '@theme/i18n';
import { paneFrame, windowBody, windowTabStrip } from '@theme/lib/frames';
import { cn } from '@theme/lib/utils';
import { computed, ref } from 'vue';
import MainView from './MainView.vue';
import TabStrip from './TabStrip.vue';

interface Props {
  projectVisible: boolean;
  projectWidth: number;
  opsVisible: boolean;
  opsHeight: number;
  /** Hides the tab-strip row for a `layout: 'full'` module (`ade`), which renders its own view
   * in `#main`. */
  tabStripVisible?: boolean;
  /** `false` lets `#main` lay out its own framed panes on the chrome, so no pane sits in a
   * second frame. */
  mainFramed?: boolean;
}
const props = withDefaults(defineProps<Props>(), { tabStripVisible: true, mainFramed: true });
const emit = defineEmits<{
  resizeProject: [size: number];
  resizeOps: [size: number];
}>();

const PROJECT_MIN_PX = 180;
const PROJECT_MAX_PX = 480;
const OPS_MIN_PX = 100;
const OPS_MAX_PX = 500;

const clamp = (value: number, min: number, max: number): number =>
  Math.min(max, Math.max(min, value));

const liveProject = ref<number | null>(null);
const liveOps = ref<number | null>(null);
const projectSize = computed(() =>
  clamp(liveProject.value ?? props.projectWidth, PROJECT_MIN_PX, PROJECT_MAX_PX),
);
const dockHeight = computed(() => clamp(liveOps.value ?? props.opsHeight, OPS_MIN_PX, OPS_MAX_PX));

function commitProject(size: number): void {
  liveProject.value = null;
  emit('resizeProject', size);
}
function commitOps(size: number): void {
  liveOps.value = null;
  emit('resizeOps', size);
}
</script>

<template>
  <!-- gap-0.5 (2px) reproduces the old grid's row-gap; the dock's 6px gaps are this gap, the
       handle's h-0.5 and the status bar's mt-1. -->
  <div :class="cn(windowBody, 'workbench-shell flex-col')">
    <div class="flex flex-1 min-h-0 gap-0.5">
      <div
        v-if="projectVisible"
        :class="paneFrame"
        data-slot="side-panel"
        data-testid="project-panel"
        :style="{ flex: `0 0 ${projectSize}px` }"
      >
        <slot name="panel" />
      </div>
      <ResizeHandle
        v-if="projectVisible"
        :label="t('workbench.shell.resizeProject.label')"
        :size="projectSize"
        :min="PROJECT_MIN_PX"
        :max="PROJECT_MAX_PX"
        @live="liveProject = $event"
        @commit="commitProject"
        @cancel="liveProject = null"
      />

      <div class="min-w-0 flex-1" data-testid="main-panel">
        <div
          class="h-full flex flex-col min-w-0 min-h-0 overflow-hidden"
          :class="mainFramed ? paneFrame : undefined"
        >
          <!-- Taller than a tab (--kira-h-md, 26px) by design (h-tabbar): breathing room within
               the chrome row. -->
          <div v-if="tabStripVisible" :class="windowTabStrip" data-testid="tab-strip">
            <slot name="tab-strip"><TabStrip /></slot>
          </div>
          <div class="flex-1 min-h-0" data-testid="main-view">
            <slot name="main"><MainView /></slot>
          </div>
        </div>
      </div>
    </div>

    <template v-if="opsVisible">
      <ResizeHandle
        :label="t('workbench.shell.resizeOps.label')"
        axis="y"
        direction="reverse"
        :size="dockHeight"
        :min="OPS_MIN_PX"
        :max="OPS_MAX_PX"
        @live="liveOps = $event"
        @commit="commitOps"
        @cancel="liveOps = null"
      />
      <div
        :class="cn(paneFrame, 'shrink-0')"
        data-testid="operations-panel"
        :style="{ height: `${dockHeight}px` }"
      >
        <slot name="dock" />
      </div>
    </template>

    <!-- mt-1 (4px, two 2px row-gaps) reproduces the old grid's reserved space; gap-0.5 above
         covers one. Both apps mount a dock, so it is unconditional. -->
    <div class="shrink-0 h-statusbar mt-1" data-testid="status-bar">
      <slot name="status" />
    </div>
  </div>
</template>
