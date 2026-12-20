<script setup lang="ts">
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';

defineProps<{ hidden: number; open: boolean }>();
const emit = defineEmits<{ toggle: [] }>();
</script>

<template>
  <Button
    variant="link"
    size="inline"
    class="self-start px-2 py-1"
    data-testid="ade-branch-fold"
    :aria-expanded="open"
    @click.stop="emit('toggle')"
  >
    {{ open ? t('common.action.showLess.label') : t('common.more.label', { count: hidden }) }}
  </Button>
</template>
