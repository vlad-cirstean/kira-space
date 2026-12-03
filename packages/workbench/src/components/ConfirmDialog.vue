<script setup lang="ts">
import { watch } from 'vue';
import { useFocusReturn } from '../behaviour/focus';
import { useConfirmDialogStore } from '../state/confirmDialog';
import ConfirmDialogView from './ConfirmDialogView.vue';

defineProps<{ touch?: boolean }>();

const confirmDialogStore = useConfirmDialogStore();

// Focus goes back to whatever held it when the dialog opened (a row, a toolbar button).
const focusReturn = useFocusReturn();
watch(
  () => confirmDialogStore.open,
  (open) => {
    if (open) focusReturn.capture();
    else focusReturn.restore();
  },
  { flush: 'sync' },
);
</script>

<template>
  <!-- v-if, not just :open: reka portals each open dialog to body's end at open time, so v-if keeps
       this above dialogs it confirms over. -->
  <ConfirmDialogView
    v-if="confirmDialogStore.open"
    :open="true"
    :title="confirmDialogStore.title"
    :message="confirmDialogStore.message"
    :confirm-label="confirmDialogStore.confirmLabel"
    :secondary-label="confirmDialogStore.secondaryLabel"
    :tone="confirmDialogStore.tone"
    :pending="confirmDialogStore.busy"
    :error="confirmDialogStore.error"
    :touch="touch"
    @confirm="confirmDialogStore.acceptConfirm()"
    @secondary="confirmDialogStore.acceptSecondary()"
    @cancel="confirmDialogStore.cancelConfirm()"
  />
</template>
