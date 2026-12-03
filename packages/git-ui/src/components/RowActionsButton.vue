<script setup lang="ts">
// Callers bind click/contextmenu via attrs fallthrough.
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { t } from '@theme/i18n';
</script>

<template>
  <TooltipIconButton
    icon="ellipsis"
    data-testid="row-actions"
    :label="t('common.moreActions.tooltip')"
  />
</template>
