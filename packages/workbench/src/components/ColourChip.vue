<script setup lang="ts">
import { BAND, bandStyle, type Hue } from '@theme/colour';
import { Badge } from '@theme/components/ui/badge';
import { cn } from '@theme/lib/utils';
import type { HTMLAttributes } from 'vue';

// Inline reference to an owner (repo, environment, connection, task) inside another element: the
// owner's faint band as ground, neutral text. `null` keeps today's no-colour chip. Grey uses the
// field ground: its rest band equals the elevated ground, invisible inside dialogs and tooltips.
const props = defineProps<{ hue: Hue | null; data?: boolean; class?: HTMLAttributes['class'] }>();
</script>

<template>
  <Badge
    variant="chip"
    :data="props.data"
    :data-hue="props.hue ?? ''"
    :class="
      cn(
        props.hue === null
          ? 'bg-field text-muted-foreground'
          : props.hue === 'grey'
            ? 'bg-field text-fg'
            : `${BAND} text-fg`,
        props.class,
      )
    "
    :style="props.hue && props.hue !== 'grey' ? bandStyle(props.hue) : undefined"
  >
    <slot />
  </Badge>
</template>
