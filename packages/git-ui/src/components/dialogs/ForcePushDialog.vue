<script setup lang="ts">
/** Confirm step for `OpsState.runForcePush`: a hazard pre-flight sets `pendingForcePush`; `resolveForcePushDialog`
 *  settles the awaited promise. Default is the lease (`--force-with-lease --force-if-includes`); a protected branch
 *  also requires typing the name. Plain `--force` sits behind its own `Disclosure` confirmation, button inside the
 *  body beside its checkbox. */
import { shortSha } from '@kira/git-core';
import Disclosure from '@theme/components/Disclosure.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { Checkbox } from '@theme/components/ui/checkbox';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@theme/components/ui/dialog';
import { Field, FieldLabel } from '@theme/components/ui/field';
import { Input } from '@theme/components/ui/input';
import { t } from '@theme/i18n';
import CatalogText from '@theme/i18n/CatalogText.vue';
import Identifier from '@workbench/components/Identifier.vue';
import { computed, ref, useId, watch } from 'vue';
import type { OpsState } from '../../state/ops.ts';

const props = defineProps<{ ops: OpsState }>();

const pending = computed(() => props.ops.pendingForcePush.value);
const active = computed(() => pending.value !== undefined);
// Biome's noLabelWithoutControl cannot see through the nested shadcn `Input` to the native `<input>`; explicit for/id
// keeps the association.
const branchNameId = useId();
const plainAckId = useId();

const typedBranch = ref('');
const understandPlain = ref(false);

watch(pending, () => {
  typedBranch.value = '';
  understandPlain.value = false;
});

const protectedBy = computed(() => pending.value?.preflight.protectedBy ?? null);
const isProtected = computed(() => protectedBy.value !== null);
// The backend's ConfirmToken check gates on the resolved UPSTREAM branch name, not the LOCAL one (a stacked/renamed
// branch can track a differently-named protected upstream).
const resolvedBranch = computed(
  () => pending.value?.preflight.resolvedBranch ?? pending.value?.branch ?? '',
);
const confirmToken = computed(() => (isProtected.value ? typedBranch.value : undefined));
const branchNameMatches = computed(
  () => !isProtected.value || typedBranch.value === resolvedBranch.value,
);
const canConfirmLease = computed(() => branchNameMatches.value);
const canConfirmPlain = computed(() => branchNameMatches.value && understandPlain.value);

function cancel(): void {
  props.ops.resolveForcePushDialog(null);
}

function confirmLease(): void {
  if (!canConfirmLease.value) return;
  props.ops.resolveForcePushDialog({ plain: false, confirmToken: confirmToken.value });
}

function confirmPlain(): void {
  if (!canConfirmPlain.value) return;
  props.ops.resolveForcePushDialog({ plain: true, confirmToken: confirmToken.value });
}
</script>

<template>
  <Dialog v-if="pending" :open="active" @update:open="(v) => !v && cancel()">
    <DialogContent size="md" destructive :dirty="typedBranch !== '' || understandPlain">
      <DialogHeader>
        <DialogTitle>{{
          t('git.dialog.forcePushConfirm.title', { branch: pending.branch, remote: pending.remote })
        }}</DialogTitle>
        <DialogDescription>
          <CatalogText
            :k="
              pending.preflight.remoteTip === null
                ? 'git.dialog.forcePushConfirm.bodyNew.body'
                : 'git.dialog.forcePushConfirm.body'
            "
          >
            <template #ref><Identifier :value="`${pending.remote}/${resolvedBranch}`" /></template>
            <template #sha
              ><Identifier :value="pending.preflight.remoteTip ?? ''" :short="shortSha" /></template
            >
          </CatalogText>
          <template v-if="pending.preflight.behind > 0">
            {{ t('git.dialog.forcePushConfirm.ahead.hint', { count: pending.preflight.behind }) }}
          </template>
        </DialogDescription>
      </DialogHeader>
      <DialogBody>
        <Alert v-if="protectedBy" variant="warn">
          <AlertDescription>
            <CatalogText k="git.dialog.forcePushConfirm.protected.hint">
              <template #branch><Identifier :value="resolvedBranch" /></template>
              <template #pattern><Identifier :value="protectedBy" /></template>
            </CatalogText>
          </AlertDescription>
        </Alert>
        <Field v-if="protectedBy">
          <FieldLabel :for="branchNameId">{{ t('git.common.branchName.label') }}</FieldLabel>
          <Input
            :id="branchNameId"
            v-model="typedBranch"
            type="text"
            :placeholder="resolvedBranch"
            class="w-full"
            data-testid="force-push-confirm-branch"
          />
        </Field>

        <Disclosure meta>
          <template #label
            ><CatalogText k="git.dialog.forcePushConfirm.plain.label">
              <template #flag><code class="font-data">--force</code></template>
            </CatalogText></template
          >
          <Alert variant="warn">
            <AlertDescription>
              {{ t('git.dialog.forcePushConfirm.plain.hint') }}
            </AlertDescription>
          </Alert>
          <Field orientation="horizontal">
            <Checkbox
              :id="plainAckId"
              v-model="understandPlain"
              data-testid="force-push-plain-ack"
            />
            <FieldLabel :for="plainAckId">
              {{ t('git.dialog.forcePushConfirm.plainAck.label') }}
            </FieldLabel>
          </Field>
          <div class="flex justify-end">
            <Button
              variant="dialog-danger"
              size="kira-lg"
              :disabled="!canConfirmPlain"
              data-testid="force-push-confirm-plain"
              @click="confirmPlain"
            >
              {{ t('git.dialog.forcePushConfirm.plainConfirm.confirm') }}
            </Button>
          </div>
        </Disclosure>
      </DialogBody>

      <DialogFooter>
        <Button
          variant="dialog-danger"
          size="kira-lg"
          :disabled="!canConfirmLease"
          data-testid="force-push-confirm-lease"
          @click="confirmLease"
        >
          {{ t('git.dialog.forcePushConfirm.confirm') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
