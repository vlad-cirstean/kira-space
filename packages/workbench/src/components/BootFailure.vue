<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import EmptyState from '@theme/components/EmptyState.vue';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';

// main.ts fallback when bootstrap's hydrates reject (bad or busy DB), instead of a blank window.
// Standalone: the stores that failed to hydrate cannot render anything.
defineProps<{ appName: string; message: string }>();
const emit = defineEmits<{ retry: [] }>();
</script>

<template>
  <div class="h-full flex items-center justify-center overflow-auto p-3" data-testid="boot-failure">
    <div class="w-105 max-w-full">
      <EmptyState
        icon="warning"
        :title="t('workbench.bootFailure.title', { product: appName })"
        :description="message"
        class="whitespace-pre-wrap"
      >
        <Button
          variant="dialog-primary"
          size="kira-lg"
          data-testid="boot-failure-retry"
          @click="emit('retry')"
        >
          <CodiconIcon name="refresh" :size="13" />
          {{ t('common.action.retry.label') }}
        </Button>
      </EmptyState>
    </div>
  </div>
</template>
