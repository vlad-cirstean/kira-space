<script setup lang="ts">
import { Alert, AlertAction, AlertDescription } from '@theme/components/ui/alert';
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
import { Textarea } from '@theme/components/ui/textarea';
import { t } from '@theme/i18n';
import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { computed } from 'vue';
import { useCopyAsCurlStore } from './state/curl';

const copyAsCurlStore = useCopyAsCurlStore();

// Generated command, masked by default: secrets stay {{token}} until Show secret values, gated by `revealSecretValues`'s `revealVariable` calls (http/state/variables.ts four-outcome flow). Built on ui/dialog and the shared Alert `note`/`warn` variants.
const command = computed(() => copyAsCurlStore.currentCurlCommand());

const maskedNames = computed(() =>
  copyAsCurlStore.deferredNames.filter(
    (name) => copyAsCurlStore.revealedSecretValues[name] === undefined,
  ),
);
const hasRevealedAny = computed(() => Object.keys(copyAsCurlStore.revealedSecretValues).length > 0);

const stripTone = computed<'info' | 'warn'>(() => (hasRevealedAny.value ? 'warn' : 'info'));
// True while any name is still masked: nothing revealed yet, or one reveal succeeded while another was cancelled, errored or declined.
const stripText = computed(() => {
  const masked = maskedNames.value;
  if (masked.length === 0) return t('studio.api.curl.realSecrets.body');
  const names = masked.join(', ');
  return t(
    hasRevealedAny.value
      ? 'studio.api.curl.secretsStillHidden.body'
      : 'studio.api.curl.secretsHidden.body',
    { count: masked.length, names },
  );
});

// {{$…}} values freeze into the command on open: a `resolved` ref whose name starts with '$' is a generated dynamic value, since a deferred secret ref reaches 'resolved' only after applySecretValues.
const hasDynamicValue = computed(() =>
  (copyAsCurlStore.resolved?.refs ?? []).some(
    (r) => r.kind === 'resolved' && r.name.startsWith('$'),
  ),
);

const reveal = useAsyncAction(() => copyAsCurlStore.revealSecretValues());

function onCopy(): void {
  copyAsCurlStore.copyCurlCommand();
}

function close(): void {
  copyAsCurlStore.closeCopyAsCurlDialog();
}
</script>

<template>
  <Dialog :open="true" @update:open="(v) => !v && close()">
    <DialogContent size="xl" data-testid="copy-as-curl-dialog">
      <DialogHeader close-testid="copy-as-curl-dialog-close">
        <DialogTitle>{{ t('studio.api.copyAsCurl.title') }}</DialogTitle>
      </DialogHeader>
      <DialogBody>
        <Textarea
          :aria-label="t('common.field.command.label')"
          class="min-h-32 max-h-90 resize-y font-data"
          :model-value="command"
          readonly
          data-testid="copy-as-curl-command"
        />

        <Alert
          v-if="copyAsCurlStore.deferredNames.length > 0"
          :variant="stripTone"
          data-testid="copy-as-curl-strip"
        >
          <AlertDescription>{{ stripText }}</AlertDescription>
          <AlertAction v-if="maskedNames.length > 0 || hasRevealedAny">
            <Button
              v-if="hasRevealedAny"
              variant="dialog"
              size="kira"
              data-testid="copy-as-curl-hide"
              @click="copyAsCurlStore.hideSecretValues()"
            >
              {{ t('studio.api.copyAsCurl.hide.label') }}
            </Button>
            <Button
              v-if="maskedNames.length > 0"
              variant="dialog"
              size="kira"
              :pending="reveal.pending.value"
              data-testid="copy-as-curl-reveal"
              @click="reveal.run"
            >
              {{ t('studio.api.copyAsCurl.reveal.label') }}
            </Button>
          </AlertAction>
        </Alert>

        <FieldDescription v-if="hasDynamicValue" data-testid="copy-as-curl-dynamic-note">
          {{ t('studio.api.curl.dynamicValues.hint') }}
        </FieldDescription>

        <Alert v-if="copyAsCurlStore.error" variant="error" data-testid="copy-as-curl-error">
          <AlertDescription>{{ copyAsCurlStore.error }}</AlertDescription>
        </Alert>
      </DialogBody>

      <DialogFooter>
        <Button
          variant="dialog-primary"
          size="kira-lg"
          data-testid="copy-as-curl-copy"
          @click="onCopy"
        >
          {{ t('common.action.copy.label') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
