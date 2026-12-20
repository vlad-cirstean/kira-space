<script setup lang="ts">
import EmptyState from '@theme/components/EmptyState.vue';
import { ResizeHandle } from '@theme/components/ui/resizable';
import { useLiveSize } from '@theme/components/ui/resizable/useLiveSize';
import { t } from '@theme/i18n';
import { paneFrame, windowBody, windowTabStrip } from '@theme/lib/frames';
import { cn } from '@theme/lib/utils';
import { useElementSize } from '@vueuse/core';
import { usePersistedState } from '@workbench/behaviour/persisted';
import MainView from '@workbench/components/MainView.vue';
import TabStrip from '@workbench/components/TabStrip.vue';
import { useWorkbenchHost } from '@workbench/host';
import { computed, useTemplateRef } from 'vue';
import { useAdeReviewWindowStore } from '../state/adeReviewWindow';
import AdeReviewAgentPane from './AdeReviewAgentPane.vue';
import AdeReviewFiles from './AdeReviewFiles.vue';
import AdeReviewHeader from './AdeReviewHeader.vue';
import AdeReviewRemoved from './AdeReviewRemoved.vue';
import AdeReviewSendBar from './AdeReviewSendBar.vue';
import { useReviewComments } from './useReviewComments';
import { useReviewContext } from './useReviewContext';
import { useReviewGoToRoute } from './useReviewGoToRoute';
import { useReviewTargetRefresh } from './useReviewTargetRefresh';
import { useReviewWorkingSync } from './useReviewWorking';

// One branch: the Send / Approve bar, the files to review and this window's diff tabs.
const store = useAdeReviewWindowStore();
const target = computed(() => store.target);
const { hue } = useReviewContext(() => store.target as NonNullable<typeof store.target>);
// Tabs wear the window's task band, every kind: the window is one branch. The spread copies
// members by reference (plain properties today); only the rail colour differs from the app host.
const appHost = useWorkbenchHost();
const tabHost = { ...appHost, railColorFor: () => hue.value ?? undefined };

const comments = useReviewComments(() => store.target as NonNullable<typeof store.target>);
const openCount = computed(
  () => (comments.query.data.value ?? []).filter((c) => c.state === 'open').length,
);

useReviewWorkingSync(() => store.target);
useReviewTargetRefresh();
useReviewGoToRoute();

// Pane bounds clamp to the row (right first, then left, diffs keep CENTRE_MIN), never writing
// back, so a stored width survives a narrow window.
const LEFT_MIN = 180;
const RIGHT_MIN = 280;
const CENTRE_MIN = 320;
// Row layout in px: `gap-0.5` between children, `w-0.5` per resize handle; content width excludes
// the row's padding.
const GAP = 2;
const HANDLE = 2;
const row = useTemplateRef<HTMLElement>('row');
const { width: rowWidth } = useElementSize(row);
const chrome = 2 * (HANDLE + 2 * GAP);
// Before the first layout the row has no width: only the minimums apply.
const measured = computed(() => rowWidth.value > 0);

const rightMax = computed(() =>
  measured.value ? Math.max(RIGHT_MIN, rowWidth.value - LEFT_MIN - CENTRE_MIN - chrome) : undefined,
);
const storedRight = usePersistedState('kira.ade.review.rightWidth', 380);
const right = useLiveSize(
  () => Math.min(rightMax.value ?? Infinity, Math.max(RIGHT_MIN, storedRight.value)),
  (w) => {
    storedRight.value = w;
  },
);

const leftMax = computed(() =>
  measured.value
    ? Math.max(LEFT_MIN, rowWidth.value - CENTRE_MIN - chrome - right.size.value)
    : undefined,
);
const storedLeft = usePersistedState('kira.ade.review.leftWidth', 260);
const left = useLiveSize(
  () => Math.min(leftMax.value ?? Infinity, Math.max(LEFT_MIN, storedLeft.value)),
  (w) => {
    storedLeft.value = w;
  },
);
</script>

<template>
  <div v-if="target" class="flex h-full flex-col" data-testid="ade-review-window">
    <AdeReviewHeader :target="target" />
    <AdeReviewSendBar :target="target" :open-count="openCount" @sent="comments.refresh()" />
    <div ref="row" :class="windowBody">
      <section
        :class="cn(paneFrame, 'flex flex-none flex-col')"
        :style="{ width: `${left.size.value}px` }"
        :aria-label="t('space.ade.review.window.files.aria')"
        data-testid="ade-review-left"
      >
        <div class="min-h-0 flex-1">
          <AdeReviewFiles :target="target" />
        </div>
        <div class="flex max-h-[40%] shrink-0 flex-col overflow-auto empty:hidden">
          <AdeReviewRemoved :target="target" />
        </div>
      </section>
      <ResizeHandle
        :label="t('space.ade.panel.resize.label')"
        data-testid="ade-panel-resize-handle"
        :min="LEFT_MIN"
        :max="leftMax"
        v-bind="left.bind"
      />
      <section
        :class="cn(paneFrame, 'flex flex-1 flex-col')"
        :aria-label="t('space.ade.review.window.diffs.aria')"
        data-testid="ade-review-centre"
      >
        <div :class="windowTabStrip" data-testid="ade-review-tabs">
          <TabStrip :host="tabHost" />
        </div>
        <div class="min-h-0 flex-1">
          <MainView>
            <template #empty>
              <EmptyState
                fill
                icon="diff"
                data-testid="ade-review-empty"
                :title="t('space.ade.review.window.emptyHint.emptyHint')"
              />
            </template>
          </MainView>
        </div>
      </section>
      <ResizeHandle
        :label="t('space.ade.panel.resize.label')"
        data-testid="ade-panel-resize-handle"
        direction="reverse"
        :min="RIGHT_MIN"
        :max="rightMax"
        v-bind="right.bind"
      />
      <section
        :class="cn(paneFrame, 'flex flex-none flex-col')"
        :style="{ width: `${right.size.value}px` }"
        :aria-label="t('common.origin.agent.label')"
        data-testid="ade-review-right"
      >
        <AdeReviewAgentPane :target="target" />
      </section>
    </div>
  </div>
</template>
