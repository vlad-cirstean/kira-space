<script setup lang="ts">
import { t } from '@theme/i18n';
import TabStripNewButton from '@workbench/components/TabStripNewButton.vue';
import { useNewTerminal } from './module';

// Runs tab strip "+": a terminal at the resolved home folder, no menu (P779).
const { canOpen, open } = useNewTerminal();
</script>

<template>
  <TabStripNewButton
    :label="t('common.newTerminal.label')"
    :tooltip="
      canOpen ? t('common.newTerminal.label') : t('automations.start.homeUnavailable.tooltip')
    "
    :disabled="!canOpen"
    @click="open"
  />
</template>
