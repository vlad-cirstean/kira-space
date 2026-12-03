<script setup lang="ts">
// Row-scoped "More actions" ellipsis button shared by RefsPopover.vue, TagList.vue and StashRows.vue; callers bind
// click/contextmenu via attrs fallthrough.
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
