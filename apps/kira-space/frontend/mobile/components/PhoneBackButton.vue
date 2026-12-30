<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
</script>

<template>
  <Button size="touch-icon" variant="toolbar" :aria-label="t('common.action.back.label')">
    <CodiconIcon :name="ICON.back" :size="16" />
  </Button>
</template>
