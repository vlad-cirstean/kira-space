<script setup lang="ts">
import { floatingSurface } from '@theme/lib/frames';
import { cn } from '@theme/lib/utils';
import { reactiveOmit } from '@vueuse/core';
import type { PopoverContentEmits, PopoverContentProps } from 'reka-ui';
import { PopoverContent, PopoverPortal, useForwardPropsEmits } from 'reka-ui';
import type { HTMLAttributes } from 'vue';

defineOptions({
  inheritAttrs: false,
});

const props = withDefaults(
  defineProps<
    PopoverContentProps & {
      class?: HTMLAttributes['class'];
      destructive?: boolean;
      flush?: boolean;
    }
  >(),
  {
    align: 'center',
    sideOffset: 4,
    destructive: false,
    flush: false,
  },
);
const emits = defineEmits<PopoverContentEmits>();

const delegatedProps = reactiveOmit(props, 'class', 'destructive', 'flush');

const forwarded = useForwardPropsEmits(delegatedProps, emits);

// Same rule as DialogContent: a destructive popover opens with focus on `data-dialog-dismiss`;
// any other names its first control with `data-dialog-initial`, text selected.
function onOpenAutoFocus(event: Event): void {
  const target = (event.currentTarget as HTMLElement | null)?.querySelector<HTMLElement>(
    props.destructive ? '[data-dialog-dismiss]' : '[data-dialog-initial]',
  );
  if (!target) return;
  event.preventDefault();
  target.focus();
  if (target instanceof HTMLInputElement) target.select();
}
</script>

<template>
  <PopoverPortal>
    <PopoverContent
      data-slot="popover-content"
      v-bind="{ ...$attrs, ...forwarded }"
      @open-auto-focus="onOpenAutoFocus"
      :class="
        cn(
          floatingSurface,
          'data-open:animate-in data-closed:animate-out data-closed:fade-out-0 data-open:fade-in-0 data-closed:zoom-out-95 data-open:zoom-in-95 data-[side=bottom]:slide-in-from-top-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 flex flex-col gap-2.5 p-2.5 text-kira-md duration-100 z-(--kira-z-popover) w-72 max-w-(--reka-popover-content-available-width) origin-(--reka-popover-content-transform-origin) outline-hidden',
          // List popover with its own header, scroll list and footer rows.
          props.flush && 'gap-0 overflow-hidden p-0',
          props.class,
        )
      "
    >
      <slot />
    </PopoverContent>
  </PopoverPortal>
</template>
