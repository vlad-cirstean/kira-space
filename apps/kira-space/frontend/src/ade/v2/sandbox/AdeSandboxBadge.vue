<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Badge } from '@theme/components/ui/badge';
import type { SandboxChipModel } from '../board/sandboxChip';

// The task's sandbox setting; shared by the desktop chip and the read-only phone badge.
defineProps<{ model: SandboxChipModel }>();
</script>

<template>
  <Badge
    :variant="model.denied ? 'warn' : 'default'"
    class="max-w-full"
    data-testid="ade-sandbox-chip"
    :data-access="model.access"
    :data-network="model.network"
    :data-coverage="model.coverage"
    :data-denied="model.denied || undefined"
  >
    <CodiconIcon name="shield" :size="12" />
    <span class="truncate">{{ model.label }}</span>
  </Badge>
</template>
