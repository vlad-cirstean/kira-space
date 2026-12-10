<script setup lang="ts">
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';

// Reply and Terminal for a question, Take over for a stuck run; the caller gates on agent input.
defineProps<{ kind: string; sessionId: string }>();
defineEmits<{ reply: []; takeOver: [] }>();
</script>

<template>
  <span class="flex gap-2 pt-1">
    <Button
      v-if="kind === 'question'"
      size="touch"
      variant="dialog-primary"
      data-testid="needs-reply"
      @click="$emit('reply')"
    >
      {{ t('space.common.reply.label') }}
    </Button>
    <Button v-if="kind === 'question'" size="touch" as-child variant="dialog" class="no-underline">
      <RouterLink :to="{ name: 'terminal', params: { sessionId } }" data-testid="needs-terminal">
        {{ t('common.module.terminal.label') }}
      </RouterLink>
    </Button>
    <Button
      v-else-if="kind === 'stuck run'"
      size="touch"
      variant="dialog"
      data-testid="needs-take-over"
      @click="$emit('takeOver')"
    >
      {{ t('common.action.takeOver.label') }}
    </Button>
  </span>
</template>
