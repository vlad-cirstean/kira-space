<script setup lang="ts">
import { TooltipProvider } from '@theme/components/ui/tooltip';
import type { Component } from 'vue';

// git-ui is a separate Vue app with no host `TooltipProvider`: wrap the root `mount()` creates in
// the one every Tooltip and AttributeTooltip needs.
defineProps<{ root: Component; rootProps: Record<string, unknown> }>();
</script>

<template>
  <TooltipProvider>
    <component :is="root" v-bind="rootProps" />
  </TooltipProvider>
</template>
