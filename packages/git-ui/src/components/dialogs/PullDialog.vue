<script setup lang="ts">
/** Confirm for `OpsState.runPull`'s `dirtyNonFastForward` blocker (`stashAndCarry`), shaped like
 *  `CheckoutDialog.vue`. `PullPreflight.routes` only offers `"stashAndCarry"` (a merge/rebase cannot discard local
 *  changes), so `resolvePullDialog` takes a `boolean`. */
import type { PullPreflight } from '@kira/git-ipc';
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
import { t } from '@theme/i18n';
import CatalogText from '@theme/i18n/CatalogText.vue';
import Identifier from '@workbench/components/Identifier.vue';
import { computed } from 'vue';
import type { OpsState } from '../../state/ops.ts';

const props = defineProps<{ ops: OpsState }>();

const pending = computed<PullPreflight | undefined>(() => props.ops.pendingPull.value);
const active = computed(() => pending.value !== undefined);

function cancel(): void {
  props.ops.resolvePullDialog(false);
}

function stashAndCarry(): void {
  props.ops.resolvePullDialog(true);
}
</script>

<template>
  <Dialog v-if="pending" :open="active" @update:open="(v) => !v && cancel()">
    <DialogContent size="sm">
      <DialogHeader>
        <DialogTitle>{{ t('git.dialog.pull.title') }}</DialogTitle>
        <DialogDescription>
          <CatalogText k="git.dialog.pull.body">
            <template #strategy><Identifier :value="pending.strategy" /></template>
          </CatalogText>
        </DialogDescription>
      </DialogHeader>
      <DialogBody>
        <Alert variant="warn">
          <AlertDescription>
            {{ t('git.dialog.pull.stash.hint') }}
          </AlertDescription>
        </Alert>
      </DialogBody>

      <DialogFooter>
        <Button
          variant="dialog-primary"
          size="kira-lg"
          data-testid="pull-stash-and-carry"
          @click="stashAndCarry"
        >
          {{ t('git.dialog.pull.stashAndPull.confirm') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
