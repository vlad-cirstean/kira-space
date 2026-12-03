<script setup lang="ts">
import { Alert, AlertAction, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';

// Failed config save; a conflict (file changed on disk) offers Refresh and Overwrite.
// `testidPrefix` gives `<prefix>-save-error`, `-reload`, `-overwrite`.
withDefaults(
  defineProps<{
    error: string;
    conflict: boolean;
    testidPrefix: string;
    variant?: 'error' | 'warn';
  }>(),
  { variant: 'error' },
);
const emit = defineEmits<{ reload: []; overwrite: [] }>();
</script>

<template>
  <Alert v-if="error" :variant="variant" :data-testid="`${testidPrefix}-save-error`">
    <AlertDescription><slot>{{ error }}</slot></AlertDescription>
    <AlertAction v-if="conflict || $slots.action">
      <slot v-if="!conflict" name="action" />
      <Button
        v-if="conflict"
        variant="link"
        size="inline"
        :data-testid="`${testidPrefix}-reload`"
        @click="emit('reload')"
      >
        {{ t('common.action.refresh.label') }}
      </Button>
      <Button
        v-if="conflict"
        variant="link"
        size="inline"
        :data-testid="`${testidPrefix}-overwrite`"
        @click="emit('overwrite')"
      >
        {{ t('common.action.overwrite.label') }}
      </Button>
    </AlertAction>
  </Alert>
</template>
