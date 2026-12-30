<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { rowMeta } from '@theme/lib/rowVariants';
import AdeActivityIcon from '../AdeActivityIcon.vue';
import type { ActivityKind } from '../activity';

defineProps<{ kind: ActivityKind; icon: string; name: string; ago: string }>();
</script>

<template>
  <span class="flex min-w-0 items-center gap-1.5">
    <AdeActivityIcon :kind="kind" bare />
    <CodiconIcon :name="icon" :size="13" class="shrink-0" data-testid="session-agent" />
    <span class="min-w-0 flex-1 truncate font-data">{{ name }}</span>
    <slot />
    <span class="shrink-0" :class="rowMeta">{{ ago }}</span>
  </span>
</template>
