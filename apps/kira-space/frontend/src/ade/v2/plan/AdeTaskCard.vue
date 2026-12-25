<script setup lang="ts">
import { bandStyle } from '@theme/colour';
import TruncatedText from '@theme/components/TruncatedText.vue';
import { Card } from '@theme/components/ui/card';
import { t } from '@theme/i18n';
import { useShortcut } from '@workbench/shortcuts/useShortcut';
import { computed, useTemplateRef } from 'vue';
import HostBadge from '../../../hosts/HostBadge.vue';
import AdeOrchestratorBadge from '../AdeOrchestratorBadge.vue';
import AdeParentChip from '../AdeParentChip.vue';
import AdeTaskStatus from '../AdeTaskStatus.vue';
import AdeAutomationChip from '../automation/AdeAutomationChip.vue';
import AdeSandboxChip from '../sandbox/AdeSandboxChip.vue';
import AdeLastSaid from '../sessions/AdeLastSaid.vue';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import AdeBranchFoldToggle from './AdeBranchFoldToggle.vue';
import AdeBranchRow from './AdeBranchRow.vue';
import AdeEstimateChip from './AdeEstimateChip.vue';
import AdeOpStatus from './AdeOpStatus.vue';
import AdeTagIcon from './AdeTagIcon.vue';
import AdeTaskAddMenu from './AdeTaskAddMenu.vue';
import AdeTaskChildren from './AdeTaskChildren.vue';
import AdeTaskKey from './AdeTaskKey.vue';
import AdeTaskSessions from './AdeTaskSessions.vue';
import AdeTaskTitle from './AdeTaskTitle.vue';
import { TASK_TAG_GLYPH } from './glyphs';
import {
  GROUND_CARD,
  GROUND_HEAD,
  GROUND_HEAD_SELECTED,
  HOVER_OVERLAY,
  TASK_EDGE,
  TASK_EDGE_SELECTED,
  TASK_LEAD,
  TASK_STATUS_CELL,
  TASK_TIME_CELL,
} from './taskGrid';
import type { BranchRowModel, CardModel } from './usePlanModel';
import { useTaskMenu } from './useTaskMenu';

const props = defineProps<{ card: CardModel }>();
const emit = defineEmits<{ select: []; forcePush: [row: BranchRowModel] }>();

const ui = useAdeBoardUiStore();
const foldOpen = computed(() => ui.foldOpen('card', props.card.task.id));
const taskMenu = useTaskMenu(() => props.card);

const tagGlyph = computed(() => props.card.tag);

const head = useTemplateRef<HTMLElement>('head');
useShortcut(head, ['menu.open'], () => {
  if (head.value) taskMenu.openAt(head.value);
});

const draftRepoIds = computed(() =>
  props.card.rows.filter((r) => r.branch.name === '').map((r) => r.branch.codeRepoId),
);
const selected = computed(() => ui.selectedTaskId === props.card.task.id);
const boxClass = computed(() => {
  return ['bg-chrome cursor-grab', selected.value ? TASK_EDGE_SELECTED : TASK_EDGE, GROUND_CARD];
});
</script>

<template>
  <div
    class="flex items-start gap-2"
    data-ade-task=""
    data-testid="ade-task"
    :data-task-id="card.task.id"
    :data-selected="selected || undefined"
  >
    <Card
      variant="section"
      :data-task-id="card.task.id"
      class="box-border flex min-w-0 flex-1 flex-col overflow-hidden in-[.sortable-fallback]:max-h-board-row in-[.sortable-fallback]:max-w-64 in-[.sortable-fallback]:shadow-kira"
      :class="boxClass"
      :style="bandStyle(card.hue)"
      :aria-current="selected || undefined"
      data-testid="ade-card"
      @contextmenu="taskMenu.open"
    >
      <!-- biome-ignore lint/a11y/useSemanticElements: the header holds block content a button cannot. -->
      <div
        ref="head"
        class="group/head box-border flex h-board-row w-full items-center gap-1.5 px-2"
        :class="selected ? GROUND_HEAD_SELECTED : GROUND_HEAD"
        role="button"
        tabindex="0"
        :aria-label="t('space.ade.plan.card.open.aria', { title: card.title })"
        data-testid="ade-card-head"
        @click="emit('select')"
        @keydown.enter.self="emit('select')"
        @keydown.space.self.prevent="emit('select')"
      >
        <span :class="TASK_LEAD" data-testid="ade-row-lead">
          <AdeTaskSessions
            v-if="card.sessions"
            :task-id="card.task.id"
            :sessions="card.sessions"
            size="lg"
          />
        </span>
        <div
          class="flex min-w-0 flex-1 flex-col justify-center gap-0.5"
          data-testid="ade-head-lines"
        >
          <div class="flex h-4.5 min-w-0 items-center gap-1.5" data-testid="ade-head-title">
            <span class="relative flex min-w-0 flex-1 items-center gap-1.5">
              <AdeTaskTitle :card="card" />
              <span
                class="hidden group-hover/head:flex group-focus-visible/head:flex group-has-[:focus-visible]/head:flex has-[[data-state=open]]:flex has-[[data-pinned]]:flex"
                :class="HOVER_OVERLAY"
                data-testid="ade-card-actions"
              >
                <AdeTaskAddMenu :card="card" />
              </span>
            </span>
            <AdeTaskKey :card="card" />
          </div>
          <div class="flex h-4.5 min-w-0 items-center gap-1.5" data-testid="ade-head-meta">
            <span :class="TASK_STATUS_CELL"
              ><AdeTaskStatus :line="card.line" :waits="card.waits" /></span
            >
            <span
              class="min-w-0 flex-1 text-kira-sm leading-3.5 text-subtle"
              data-testid="ade-card-meta"
              ><TruncatedText :text="card.meta" /></span
            >
            <span
              class="flex min-w-0 items-center gap-1 overflow-hidden"
              data-testid="ade-head-chips"
            >
              <AdeTagIcon
                v-if="tagGlyph"
                :glyph="TASK_TAG_GLYPH[tagGlyph.kind]"
                :kind="tagGlyph.kind"
                :label="tagGlyph.label"
                :tip="tagGlyph.tip"
                :tone="tagGlyph.tone"
              />
              <AdeOrchestratorBadge v-if="card.orchestrator" icon-only />
              <HostBadge v-if="card.task.hostId" :host-id="card.task.hostId" class="max-w-24" />
              <AdeSandboxChip :task="card.task" />
              <AdeOpStatus :task-id="card.task.id" />
              <AdeAutomationChip :task-id="card.task.id" />
              <span v-if="card.parent" class="inline-flex min-w-0 max-w-24">
                <AdeParentChip
                  :parent="card.parent"
                  @select="card.parent && ui.select(card.parent.id)"
                />
              </span>
            </span>
            <span :class="TASK_TIME_CELL" data-testid="ade-time-cell"
              ><AdeEstimateChip :card="card" /></span
            >
          </div>
        </div>
      </div>
      <div v-if="card.lastSaid" class="px-2 pb-1">
        <AdeLastSaid :session="card.lastSaid" testid="ade-card-last-said" />
      </div>
      <AdeBranchRow
        v-for="row in foldOpen ? card.rows : card.foldRows"
        :key="row.id"
        :row="row"
        :hue="card.hue"
        :draft-repo-ids="draftRepoIds"
        editable
        @force-push="emit('forcePush', row)"
      />
      <AdeBranchFoldToggle
        v-if="card.foldHidden > 0"
        :hidden="card.foldHidden"
        :open="foldOpen"
        @toggle="ui.setFoldOpen('card', card.task.id, !foldOpen)"
      />
      <AdeTaskChildren v-if="card.orchestrator" :card="card" />
    </Card>
  </div>
</template>
