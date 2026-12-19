<script setup lang="ts">
import { Separator } from '@theme/components/ui/separator';

// Spacer between toolbar groups; `visible` draws the muted rule where the gap alone
// does not split them.
defineProps<{ visible?: boolean }>();
</script>

<template>
  <Separator
    data-testid="toolbar-separator"
    orientation="vertical"
    decorative
    class="mx-0.5 shrink-0 data-[orientation=vertical]:h-3.5 data-[orientation=vertical]:self-center"
    :class="visible ? 'bg-subtle/50' : 'bg-transparent'"
  />
</template>
