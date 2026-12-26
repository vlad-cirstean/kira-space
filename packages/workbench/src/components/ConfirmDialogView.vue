<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@theme/components/ui/dialog';

// One confirm look: danger focuses the header X (Enter closes), primary the confirm button. `touch`
// gives 44px buttons. `cancelLabel` adds a leading Cancel button (emits `cancel`, as X does).
const props = withDefaults(
  defineProps<{
    open: boolean;
    title: string;
    message: string;
    confirmLabel: string;
    secondaryLabel?: string;
    cancelLabel?: string;
    confirmDisabled?: boolean;
    tone: 'danger' | 'primary';
    pending?: boolean;
    error?: string;
    touch?: boolean;
    testids?: Partial<
      Record<'root' | 'close' | 'message' | 'cancel' | 'secondary' | 'confirm' | 'error', string>
    >;
  }>(),
  {
    secondaryLabel: '',
    cancelLabel: '',
    confirmDisabled: false,
    pending: false,
    error: '',
    touch: false,
    testids: () => ({}),
  },
);
const emit = defineEmits<{ confirm: []; secondary: []; cancel: [] }>();

const ids = {
  root: 'confirm-dialog',
  close: 'confirm-dialog-close',
  message: 'confirm-dialog-message',
  cancel: 'confirm-dialog-cancel',
  secondary: 'confirm-dialog-secondary',
  confirm: 'confirm-dialog-confirm',
  error: 'confirm-dialog-error',
};
const id = (name: keyof typeof ids): string => props.testids[name] ?? ids[name];
</script>

<template>
  <Dialog :open="open" @update:open="(v) => !v && !pending && emit('cancel')">
    <DialogContent size="sm" :destructive="tone === 'danger'" :data-testid="id('root')">
      <DialogHeader :close-testid="id('close')">
        <DialogTitle class="break-all">{{ title }}</DialogTitle>
      </DialogHeader>

      <DialogBody>
        <p v-if="message" class="m-0 whitespace-pre-wrap" :data-testid="id('message')">{{
          message
        }}</p>
        <slot />
        <Alert v-if="error" variant="error" :data-testid="id('error')">
          <AlertDescription>{{ error }}</AlertDescription>
        </Alert>
      </DialogBody>

      <DialogFooter>
        <!-- While one choice runs, none of the others can be taken. -->
        <fieldset class="contents" :disabled="pending">
          <Button
            v-if="cancelLabel"
            variant="dialog"
            :size="touch ? 'touch' : 'kira-lg'"
            :class="touch ? 'flex-1' : undefined"
            :data-testid="id('cancel')"
            @click="!pending && emit('cancel')"
          >
            {{ cancelLabel }}
          </Button>
          <Button
            v-if="secondaryLabel"
            variant="dialog"
            :size="touch ? 'touch' : 'kira-lg'"
            :class="touch ? 'flex-1' : undefined"
            :data-testid="id('secondary')"
            @click="!pending && emit('secondary')"
          >
            {{ secondaryLabel }}
          </Button>
          <Button
            data-dialog-initial
            :variant="tone === 'danger' ? 'dialog-danger' : 'dialog-primary'"
            :size="touch ? 'touch' : 'kira-lg'"
            :class="touch ? 'flex-1' : undefined"
            :pending="pending"
            :disabled="confirmDisabled"
            :data-testid="id('confirm')"
            @click="emit('confirm')"
          >
            {{ confirmLabel }}
          </Button>
        </fieldset>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
