<script setup lang="ts">
/** Post-switch confirm for `OpsState.runCheckout` (`#maybePromptPostCheckoutPull`), shaped like `PullDialog.vue`;
 *  only Pull now / Not now. */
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

const pending = computed(() => props.ops.pendingPostCheckoutPull.value);
const active = computed(() => pending.value !== undefined);

function notNow(): void {
  props.ops.resolvePostCheckoutPullDialog(false);
}

function pullNow(): void {
  props.ops.resolvePostCheckoutPullDialog(true);
}
</script>

<template>
  <Dialog v-if="pending" :open="active" @update:open="(v) => !v && notNow()">
    <DialogContent size="sm">
      <DialogHeader>
        <DialogTitle>{{ t('git.dialog.postCheckoutPullConfirm.title') }}</DialogTitle>
        <DialogDescription>
          <CatalogText
            k="git.dialog.postCheckoutPullConfirm.body"
            :params="{ count: pending.behind }"
          >
            <template #branch><strong>{{ pending.branch }}</strong></template>
            <template #upstream><Identifier :value="pending.upstreamShortName" /></template>
          </CatalogText>
        </DialogDescription>
      </DialogHeader>
      <DialogBody> </DialogBody>

      <DialogFooter>
        <Button
          variant="dialog-primary"
          size="kira-lg"
          data-testid="post-checkout-pull-now"
          @click="pullNow"
        >
          {{ t('git.dialog.postCheckoutPullConfirm.confirm') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
