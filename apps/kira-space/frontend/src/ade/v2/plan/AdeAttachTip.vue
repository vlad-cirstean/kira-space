<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import type { AttachFact } from './attach';

// Tooltip of a row's attach state; the bare slot when the row has none.
defineProps<{ attach: AttachFact | null }>();
</script>

<template>
  <Tooltip v-if="attach">
    <TooltipTrigger as-child><slot /></TooltipTrigger>
    <TooltipContent>
      <TooltipDetails :title="attach.title" :hint="attach.tip" />
    </TooltipContent>
  </Tooltip>
  <slot v-else />
</template>
