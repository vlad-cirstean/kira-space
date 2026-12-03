<script setup lang="ts">
import type { ShortcutId } from '@shared/domain/shortcuts';
import type { CodiconSize } from '@theme/CodiconIcon.vue';
import CodiconIcon from '@theme/CodiconIcon.vue';
import ShortcutKbd from '@theme/components/ShortcutKbd.vue';
import type { ButtonVariants } from '@theme/components/ui/button';
import { Button } from '@theme/components/ui/button';
import {
  Tooltip,
  TooltipContent,
  TooltipDisabledTrigger,
  TooltipTrigger,
} from '@theme/components/ui/tooltip';
import { ariaKeyShortcuts } from '@theme/shortcutText';
import { computed, useTemplateRef } from 'vue';

// Shared Tooltip > Button > CodiconIcon shape. `label` is tooltip text and `aria-label`;
// `ariaLabel` overrides. Other attrs reach the Button via $attrs (no single root to inherit onto).
defineOptions({ inheritAttrs: false });

withDefaults(
  defineProps<{
    icon: string;
    label: string;
    ariaLabel?: string;
    iconSize?: CodiconSize;
    disabledTrigger?: boolean;
    variant?: ButtonVariants['variant'];
    size?: ButtonVariants['size'];
    /** Tone of a `dialog` outline; see Button. */
    outline?: ButtonVariants['outline'];
    /** `aria-pressed`; the toolbar variant draws the pressed look from it. */
    pressed?: boolean;
    /** Colours the icon for a state: `ok` (done, on), `warn` or `error`. */
    tone?: 'ok' | 'warn' | 'error' | 'info';
    /** Registry chord this button runs: a `ShortcutKbd` after the label, `aria-keyshortcuts` on the button. */
    shortcut?: ShortcutId;
    /** `data-testid` of the tooltip body. */
    contentTestid?: string;
  }>(),
  {
    ariaLabel: undefined,
    iconSize: 13,
    disabledTrigger: false,
    variant: 'toolbar',
    size: 'kira-icon',
    outline: undefined,
    pressed: undefined,
    tone: undefined,
    shortcut: undefined,
    contentTestid: undefined,
  },
);

// Sites use `ref="x"` expecting `x.value.$el` to be the button, but this root is `Tooltip` plus a
// teleported sibling, so `$el` is unreliable; re-exposed off the real ref.
const buttonRef = useTemplateRef<{ $el: HTMLElement }>('buttonRef');
defineExpose({ $el: computed(() => buttonRef.value?.$el) });
</script>

<template>
  <Tooltip>
    <TooltipTrigger as-child>
      <TooltipDisabledTrigger
        v-if="disabledTrigger"
        :disabled="$attrs.disabled !== undefined && $attrs.disabled !== false"
      >
        <Button
          ref="buttonRef"
          :variant="variant"
          :outline="outline"
          :size="size"
          :aria-label="ariaLabel ?? label"
          :aria-pressed="pressed"
          :aria-keyshortcuts="shortcut && ariaKeyShortcuts(shortcut)"
          :data-tone="tone"
          v-bind="$attrs"
        >
          <CodiconIcon :name="icon" :size="iconSize" />
          <slot name="badge" />
        </Button>
      </TooltipDisabledTrigger>
      <Button
        v-else
        ref="buttonRef"
        :variant="variant"
        :outline="outline"
        :size="size"
        :aria-label="ariaLabel ?? label"
        :aria-pressed="pressed"
        :aria-keyshortcuts="shortcut && ariaKeyShortcuts(shortcut)"
        :data-tone="tone"
        v-bind="$attrs"
      >
        <CodiconIcon :name="icon" :size="iconSize" />
        <slot name="badge" />
      </Button>
    </TooltipTrigger>
    <TooltipContent :data-testid="contentTestid"
      ><slot>{{ label }}</slot><ShortcutKbd v-if="shortcut" :id="shortcut" /></TooltipContent
    >
  </Tooltip>
</template>
