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
import { FieldDescription } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import AdePortResult from './AdePortResult.vue';
import type { PortResult } from './types';

// Frame shared by the export and import dialogs: title, hint, error with retry, result or body.
withDefaults(
  defineProps<{
    title: string;
    hint: string;
    testid: string;
    error: string | null;
    busy: boolean;
    result: PortResult | null;
    showWritten?: boolean;
    dirty?: boolean;
  }>(),
  { showWritten: true },
);
const open = defineModel<boolean>('open', { required: true });
defineEmits<{ retry: [] }>();
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent size="2xl" fixed-height :dirty="dirty" :data-testid="testid">
      <DialogHeader close-testid="ade-port-close">
        <DialogTitle>{{ title }}</DialogTitle>
      </DialogHeader>
      <DialogBody>
        <AdePortResult v-if="result" :result="result" :show-written="showWritten" />
        <template v-else>
          <FieldDescription>{{ hint }}</FieldDescription>
          <template v-if="error">
            <Alert variant="error" data-testid="ade-port-error">
              <AlertDescription>{{ error }}</AlertDescription>
            </Alert>
            <div>
              <Button
                variant="dialog"
                size="kira-lg"
                :pending="busy"
                data-testid="ade-port-retry"
                @click="$emit('retry')"
              >
                {{ t('space.ade.port.retry.label') }}
              </Button>
            </div>
          </template>
          <slot />
        </template>
      </DialogBody>
      <DialogFooter v-if="!result">
        <slot name="footer" />
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
