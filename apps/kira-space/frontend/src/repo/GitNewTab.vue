<script setup lang="ts">
import { moduleShortcut } from '@shared/domain/moduleShortcuts';
import { t } from '@theme/i18n';
import TabStripNewButton from '@workbench/components/TabStripNewButton.vue';
import { computed } from 'vue';
import { openActiveRepoTerminal } from '../state/repoTabs';
import { GENERAL_WORKSPACE, useWorkspaceStore } from '../state/workspace';

// The Git module's tab-strip "+": a terminal at the active repository's root, on the shared TabStripNewButton both apps use.
const workspaceStore = useWorkspaceStore();

const visible = computed(() => workspaceStore.active !== GENERAL_WORKSPACE);

function onClick(): void {
  openActiveRepoTerminal();
}
</script>

<template>
  <TabStripNewButton
    v-if="visible"
    :label="t('common.newTerminal.label')"
    :tooltip="t('space.repo.newTerminal.tooltip')"
    :shortcut="moduleShortcut('git', 'app.new')"
    @click="onClick"
  />
</template>
