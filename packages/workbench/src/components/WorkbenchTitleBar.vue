<script setup lang="ts" generic="M extends string">
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import type { KeepAwakeStatus } from '../bridge/wireTypes';
import type { ModeRegistry } from '../modes';
import ModeSwitcher from './ModeSwitcher.vue';
import TitleBarBase from './TitleBar.vue';
import TitleBarTitle from './TitleBarTitle.vue';
import TitleBarWindowActions from './TitleBarWindowActions.vue';

// Title bar: app title, mode switcher, panel toggles, Settings, window actions. Props in, events
// out; `beforeModeChange` can veto.
const props = defineProps<{
  order: readonly M[];
  modes: ModeRegistry<M>;
  active: M;
  appTitle: string;
  appIcon?: string;
  panelLabel: string;
  projectVisible: boolean;
  operationsVisible: boolean;
  keepAwake: KeepAwakeStatus;
  beforeModeChange?: (mode: M) => boolean | Promise<boolean>;
}>();

const emit = defineEmits<{
  select: [mode: M];
  toggleProject: [];
  toggleOperations: [];
  openSettings: [];
  toggleKeepAwake: [];
  newWindow: [];
}>();

async function onSelect(mode: M): Promise<void> {
  if (props.beforeModeChange && !(await props.beforeModeChange(mode))) return;
  emit('select', mode);
}
</script>

<template>
  <TitleBarBase>
    <!-- First in-flow child at the traffic-light inset; icon and text stay in the drag region. -->
    <div class="flex min-w-0 shrink-0 items-center gap-1.5" data-testid="titlebar-app-title">
      <img
        v-if="appIcon"
        :src="appIcon"
        alt=""
        aria-hidden="true"
        class="size-4 shrink-0 [border-radius:22.37%]"
      >
      <TitleBarTitle>{{ appTitle }}</TitleBarTitle>
    </div>
    <ModeSwitcher :order="order" :modes="modes" :active="active" @select="onSelect" />

    <!-- Interactive children override --wails-draggable (wails-no-drag), or a click starts a window
         drag. Filled icon when a panel is visible, codicon "-off" otherwise. -->
    <div class="flex items-center gap-0.5 ml-auto wails-no-drag">
      <slot name="status" />
      <TooltipIconButton
        :icon="projectVisible ? 'layout-sidebar-left' : 'layout-sidebar-left-off'"
        :label="panelLabel"
        :icon-size="16"
        variant="title"
        size="title"
        :aria-pressed="projectVisible"
        shortcut="view.toggleProjectPanel"
        data-testid="toggle-project-panel"
        @click="emit('toggleProject')"
      />
      <TooltipIconButton
        :icon="operationsVisible ? 'layout-panel' : 'layout-panel-off'"
        :label="t('common.module.operations.label')"
        :icon-size="16"
        variant="title"
        size="title"
        :aria-pressed="operationsVisible"
        shortcut="view.toggleOperationsPanel"
        data-testid="toggle-operations-panel"
        @click="emit('toggleOperations')"
      />
      <TooltipIconButton
        :icon="ICON.settings"
        :label="t('common.module.settings.label')"
        :icon-size="16"
        variant="title"
        size="title"
        shortcut="app.settings"
        data-testid="open-settings"
        @click="emit('openSettings')"
      />
      <TitleBarWindowActions
        :keep-awake="keepAwake"
        @toggle-keep-awake="emit('toggleKeepAwake')"
        @new-window="emit('newWindow')"
      />
    </div>

    <template #settings>
      <slot name="settings" />
    </template>
  </TitleBarBase>
</template>
