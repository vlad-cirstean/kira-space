<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { BAND, bandStyle, hueOfName } from '@theme/colour';
import TruncatedText from '@theme/components/TruncatedText.vue';
import { cn } from '@theme/lib/utils';
import { computed } from 'vue';
import ViewToolbar from './ViewToolbar.vue';

// A view's head: kind icon, title with a dim prefix, badges (default slot), actions. `color` (the
// owner's stored colour name) paints the whole head with the owner's faint band; no colour or
// `none` leaves plain chrome. `lead` adds a leading icon before the kind icon (an engine icon);
// `title` replaces the title text (a picker). Attrs (a `data-*` marker) go to the toolbar.
defineOptions({ inheritAttrs: false });

const props = withDefaults(
  defineProps<{
    color?: string;
    icon: string;
    iconClass?: string;
    prefix?: string;
    title?: string;
    testid?: string;
    titleTestid?: string;
  }>(),
  {
    color: undefined,
    iconClass: 'text-muted-foreground',
    prefix: undefined,
    title: undefined,
    testid: undefined,
    titleTestid: undefined,
  },
);

const hue = computed(() => hueOfName(props.color));
const fullTitle = computed(() => `${props.prefix ?? ''}${props.title ?? ''}`);
</script>

<template>
  <ViewToolbar
    v-bind="$attrs"
    :class="cn(hue && BAND)"
    :style="bandStyle(hue)"
    :data-hue="hue ?? ''"
    :data-testid="testid"
  >
    <span v-if="$slots.lead" class="flex size-4 shrink-0 items-center justify-center"
      ><slot name="lead" /></span
    >
    <span :class="cn('flex size-4 shrink-0 items-center justify-center', iconClass)"
      ><CodiconIcon :name="icon" :size="13" /></span
    >
    <slot name="title"
      ><span class="min-w-0 text-kira-md text-fg" :data-testid="titleTestid"
        ><TruncatedText :text="fullTitle"
          ><span v-if="prefix" class="text-subtle">{{ prefix }}</span>{{ title }}</TruncatedText
        ></span
      ></slot
    >
    <slot />
    <div v-if="$slots.actions" class="ml-auto flex shrink-0 items-center gap-1">
      <slot name="actions" />
    </div>
  </ViewToolbar>
</template>
