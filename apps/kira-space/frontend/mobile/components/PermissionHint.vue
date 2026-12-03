<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { t } from '@theme/i18n';

// The phone cannot grant the permission itself.
defineProps<{ what: string }>();
</script>

<template>
  <Alert variant="info" strip data-testid="permission-hint">
    <AlertDescription> {{ what }} {{ t('mobile.permission.allow.hint') }} </AlertDescription>
  </Alert>
</template>
