<script setup lang="ts">
import { Button } from '@theme/components/ui/button';
import { dialogBodyClass, dialogFooterClass, dialogHeaderClass } from '@theme/components/ui/dialog';
import { Input } from '@theme/components/ui/input';
import { t } from '@theme/i18n';
import { dialogSurface } from '@theme/lib/frames';
import { wrapSelectionOnType } from '@theme/wrapSelection';
import { useEventListener } from '@vueuse/core';
import { FocusScope } from 'reka-ui';
import { type ComponentPublicInstance, onBeforeUnmount, ref, useId, useTemplateRef } from 'vue';
import { useFocusOnMount, useFocusReturn } from '../behaviour/focus';

// Not shadcn-vue's Dialog: it portals to body, so a Popover's dismiss layer would read the prompt
// as an outside click.
defineProps<{ title: string }>();
const value = defineModel<string>({ required: true });
const emit = defineEmits<{ submit: []; close: [] }>();
const titleId = useId();

// ui/input's root is the <input>; onMounted fires exactly when prompt state goes non-null.
const inputRef = ref<ComponentPublicInstance | null>(null);
const focusReturn = useFocusReturn();
focusReturn.capture();
useFocusOnMount(inputRef);
onBeforeUnmount(() => focusReturn.restore());

// The scrim absorbs a click so it never reaches the Popover's outside-click layer; no
// close-on-backdrop, so a plain listener, not onClickOutside.
const scrimEl = useTemplateRef<HTMLElement>('scrimEl');
useEventListener(scrimEl, 'click', (e) => e.stopPropagation());
</script>

<template>
  <!-- The dialog z rung, above a bare low z-index, so every call site can share it. -->
  <div
    ref="scrimEl"
    class="fixed inset-0 flex items-center justify-center bg-scrim z-(--kira-z-dialog)"
    data-testid="text-prompt"
  >
    <FocusScope as-child trapped loop>
      <div
        role="dialog"
        aria-modal="true"
        :aria-labelledby="titleId"
        :class="[dialogSurface, 'mx-4 w-100 max-w-full flex flex-col overflow-hidden text-kira-md']"
      >
        <div :class="dialogHeaderClass">
          <div :id="titleId" class="text-kira-lg">{{ title }}</div>
        </div>
        <div :class="dialogBodyClass">
          <Input
            ref="inputRef"
            v-model="value"
            :aria-labelledby="titleId"
            data-testid="text-prompt-input"
            @keydown="wrapSelectionOnType"
            @keydown.enter="(e: KeyboardEvent) => !e.isComposing && emit('submit')"
            @keydown.escape="(e: KeyboardEvent) => !e.isComposing && emit('close')"
          />
        </div>
        <div :class="dialogFooterClass">
          <Button
            variant="dialog"
            size="kira-lg"
            data-testid="text-prompt-cancel"
            @click="emit('close')"
            >{{
              t('common.action.cancel.label')
            }}</Button
          >
          <Button
            variant="dialog-primary"
            size="kira-lg"
            data-testid="text-prompt-ok"
            @click="emit('submit')"
            >{{
              t('common.action.save.label')
            }}</Button
          >
        </div>
      </div>
    </FocusScope>
  </div>
</template>
