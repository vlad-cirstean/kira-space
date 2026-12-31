<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@theme/components/ui/dialog';
import { Textarea } from '@theme/components/ui/textarea';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { ref, watch } from 'vue';
import { newIntentKey } from '../state/useAdeWrites';

// One text box and Send, for a reply to a session or to a review comment.
const props = defineProps<{
  open: boolean;
  title: string;
  context: string;
  /** `key` stays the same for every attempt of one opening. */
  send: (text: string, key: string) => Promise<unknown>;
}>();
const emit = defineEmits<{ close: [] }>();

const message = ref('');
const replying = useTaskAction();
let key = newIntentKey();

watch(
  () => props.open,
  (o) => {
    if (!o) return;
    message.value = '';
    replying.reset();
    key = newIntentKey();
  },
);

async function submit(): Promise<void> {
  const text = message.value.trim();
  if (!text || replying.pending.value) return;
  if (await replying.run(() => props.send(text, key))) emit('close');
}
</script>

<template>
  <Dialog :open="open" @update:open="(v) => !v && emit('close')">
    <DialogContent size="sm" :dirty="message !== ''" data-testid="reply-sheet">
      <DialogHeader close-testid="reply-close">
        <DialogTitle>{{ title }}</DialogTitle>
        <DialogDescription>{{ context }}</DialogDescription>
      </DialogHeader>
      <DialogBody>
        <Textarea
          :aria-label="t('common.message.label')"
          :model-value="message"
          rows="4"
          size="touch"
          data-testid="reply-input"
          @update:model-value="(v) => (message = String(v))"
        />
        <Alert v-if="replying.error.value" variant="error" data-testid="reply-error">
          <AlertDescription>{{ replying.error.value }}</AlertDescription>
        </Alert>
      </DialogBody>
      <DialogFooter>
        <Button
          size="touch"
          variant="dialog-approve"
          class="flex-1"
          :pending="replying.pending.value"
          :disabled="!message.trim()"
          data-testid="reply-send"
          @click="submit"
        >
          {{ t('common.action.send.label') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
