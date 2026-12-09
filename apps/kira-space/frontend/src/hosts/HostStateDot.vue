<script setup lang="ts">
import type { HostState } from '@shared/domain/hosts';
import StatusDot from '@theme/components/StatusDot.vue';
import { t } from '@theme/i18n';
import { HOST_STATE_DOT, HOST_STATE_LABEL } from './hostState';

defineProps<{ state: HostState }>();
</script>

<template>
  <StatusDot
    :tone="HOST_STATE_DOT[state].tone"
    :pulse="HOST_STATE_DOT[state].pulse"
    :label="t(HOST_STATE_LABEL[state])"
    :data-state="state"
    data-testid="host-state-dot"
  />
</template>
