<script setup lang="ts">
import { Button } from '@theme/components/ui/button';
import {
  Tooltip,
  TooltipContent,
  TooltipDisabledTrigger,
  TooltipTrigger,
} from '@theme/components/ui/tooltip';
import { computed, useAttrs, useSlots, useTemplateRef } from 'vue';
import StatusBarGlyph from './StatusBarGlyph.vue';

// Status bar item: icon (omit it when the slot brings a Spinner), text, optional `tip`; `label` is
// the accessible name. Muted unless toned. Attrs reach the Button, exposed as `$el` for
// `PopoverTrigger as-child`.
defineOptions({ inheritAttrs: false });

const props = withDefaults(
  defineProps<{
    icon?: string;
    label?: string;
    tone?: 'info' | 'warn' | 'error';
    as?: string;
    disabled?: boolean;
  }>(),
  { icon: undefined, label: undefined, tone: undefined, as: 'button', disabled: false },
);

const attrs = useAttrs();
const buttonAttrs = computed(() => ({ ...attrs, 'aria-label': props.label }));
const slots = useSlots();
const hasTip = computed(() => Boolean(slots.tip));
const buttonRef = useTemplateRef<{ $el: HTMLElement }>('buttonRef');
defineExpose({ $el: computed(() => buttonRef.value?.$el) });
</script>

<template>
  <Tooltip v-if="hasTip">
    <TooltipTrigger as-child>
      <TooltipDisabledTrigger v-if="disabled" :disabled="true">
        <Button
          ref="buttonRef"
          variant="toolbar"
          size="status"
          :as="as"
          :data-tone="tone"
          v-bind="buttonAttrs"
        >
          <StatusBarGlyph :icon="icon" />
          <slot />
        </Button>
      </TooltipDisabledTrigger>
      <Button
        v-else
        ref="buttonRef"
        variant="toolbar"
        size="status"
        :as="as"
        :data-tone="tone"
        v-bind="buttonAttrs"
      >
        <StatusBarGlyph :icon="icon" />
        <slot />
      </Button>
    </TooltipTrigger>
    <TooltipContent><slot name="tip" /></TooltipContent>
  </Tooltip>
  <Button
    v-else
    ref="buttonRef"
    variant="toolbar"
    size="status"
    :as="as"
    :disabled="disabled"
    :data-tone="tone"
    v-bind="buttonAttrs"
  >
    <StatusBarGlyph :icon="icon" />
    <slot />
  </Button>
</template>
