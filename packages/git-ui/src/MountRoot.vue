<script setup lang="ts">
import { TooltipProvider } from '@theme/components/ui/tooltip';
import type { Component } from 'vue';

// git-ui is a separate Vue app, so no host `TooltipProvider` reaches it: wrap the root `mount()`
// creates in the one provider every Tooltip and the AttributeTooltip bridge need.
defineProps<{ root: Component; rootProps: Record<string, unknown> }>();
</script>

<template>
  <TooltipProvider>
    <component :is="root" v-bind="rootProps" />
  </TooltipProvider>
</template>
