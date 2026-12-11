<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import type { Hue } from '@theme/colour';
import { Skeleton } from '@theme/components/ui/skeleton';
import { cn } from '@theme/lib/utils';
import ColourBand from '@workbench/components/ColourBand.vue';
import TitleBarBase from '@workbench/components/TitleBar.vue';
import TitleBarTitle from '@workbench/components/TitleBarTitle.vue';

// Task window bar in three groups: identity (kind icon, kind label, title), `meta` facts that clip
// first when narrow, and right-aligned `actions` of 22px title buttons.
defineProps<{
  hue: Hue | null;
  icon: string;
  kind: string;
  title: string;
  loading?: boolean;
  testid: string;
  titleTestid: string;
}>();
</script>

<template>
  <ColourBand v-slot="{ banded }" :hue="hue" :data-testid="hue ? 'ade-task-band' : undefined">
    <TitleBarBase :class="banded ? 'bg-transparent' : undefined">
      <div
        class="flex min-w-0 flex-1 items-center gap-3"
        data-slot="task-window-title-bar"
        :data-testid="testid"
      >
        <div
          :class="cn('flex min-w-0 shrink-0 items-center gap-1.5', $slots.meta && 'max-w-1/2')"
          data-slot="window-identity"
        >
          <span class="flex size-4 shrink-0 items-center justify-center text-muted-foreground"
            ><CodiconIcon :name="icon" :size="16" /></span
          >
          <span class="shrink-0 text-kira-sm text-muted-foreground" data-slot="window-kind">{{
            kind
          }}</span>
          <Skeleton v-if="loading" class="h-3.5 w-40" />
          <TitleBarTitle v-else-if="title" :data-testid="titleTestid">{{ title }}</TitleBarTitle>
        </div>
        <div
          v-if="$slots.meta"
          class="flex min-w-0 flex-1 items-center gap-1.5 overflow-hidden"
          data-slot="window-meta"
        >
          <slot name="meta" />
        </div>
        <div
          v-if="$slots.actions"
          class="wails-no-drag ml-auto flex shrink-0 items-center gap-1"
          data-slot="window-actions"
        >
          <slot name="actions" />
        </div>
      </div>
    </TitleBarBase>
  </ColourBand>
</template>
