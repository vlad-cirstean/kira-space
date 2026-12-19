<script setup lang="ts">
import { rowMeta } from '@theme/lib/rowVariants';
import AdeActivityIcon from '../AdeActivityIcon.vue';
import type { ActivityKind } from '../activity';

defineProps<{ kind: ActivityKind; name: string; ago: string }>();
</script>

<template>
  <span class="flex min-w-0 items-center gap-1.5">
    <AdeActivityIcon :kind="kind" bare />
    <span class="min-w-0 flex-1 truncate font-data">{{ name }}</span>
    <slot />
    <span class="shrink-0" :class="rowMeta">{{ ago }}</span>
  </span>
</template>
