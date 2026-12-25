<script setup lang="ts">
/** Stash input dialog: **create** confirms `runStashPush`; **branch** names it, pre-flighted per
 * keystroke by `previewStashBranch`. */
import { validateRefName } from '@kira/git-core';
import type { StashBranchPreflight, StashEntry } from '@kira/git-ipc';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { Checkbox } from '@theme/components/ui/checkbox';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@theme/components/ui/dialog';
import { Field, FieldDescription, FieldError, FieldLabel } from '@theme/components/ui/field';
import { Input } from '@theme/components/ui/input';
import { t } from '@theme/i18n';
import CatalogText from '@theme/i18n/CatalogText.vue';
import { useFormErrors } from '@workbench/behaviour/formErrors';
import Identifier from '@workbench/components/Identifier.vue';
import { computed, nextTick, ref, useId, watch } from 'vue';
import { renderText } from '../../lib/text.ts';
import type { OpsState } from '../../state/ops.ts';

const props = defineProps<{
  ops: OpsState;
  /** Toggled by `AppToolbar.vue`'s "Stash" button, via `App.vue`. */
  createOpen: boolean;
  /** `kiraSpace.stash.includeUntracked`, the create form's default, re-read on every open. */
  includeUntrackedDefault: boolean;
  /** Set by `StashList.vue`'s "Create branch from stash…" action; `undefined` when branch mode is
   * closed. */
  branchTarget: StashEntry | undefined;
}>();

const emit = defineEmits<(e: 'close') => void>();

type Mode = 'create' | 'branch' | undefined;

const mode = computed<Mode>(() => {
  if (props.branchTarget !== undefined) return 'branch';
  if (props.createOpen) return 'create';
  return undefined;
});

const active = computed(() => mode.value !== undefined);

// create mode

const message = ref('');
const includeUntracked = ref(props.includeUntrackedDefault);
const keepIndex = ref(false);
const messageId = useId();
const untrackedId = useId();
const keepIndexId = useId();
/** From the changed-files selection; empty means whole worktree. Read-only: no staging UI. */
const pathspec = ref<readonly string[]>([]);

watch(
  () => props.createOpen,
  (isOpen) => {
    if (!isOpen) return;
    message.value = '';
    includeUntracked.value = props.includeUntrackedDefault;
    keepIndex.value = false;
  },
);

function cancelCreate(): void {
  emit('close');
}

async function submitCreate(): Promise<void> {
  const result = await props.ops.runStashPush({
    message: message.value.trim() === '' ? undefined : message.value.trim(),
    includeUntracked: includeUntracked.value,
    keepIndex: keepIndex.value,
    // Plain copy: a `ref` Proxy fails `structuredClone` in the mock bridge.
    paths: [...pathspec.value],
  });
  if (!result.ok) return;
  emit('close');
}

// branch mode

const branchName = ref('');
const branchPreflight = ref<StashBranchPreflight | undefined>(undefined);
const branchNameId = useId();
let previewToken = 0;

watch(
  () => props.branchTarget,
  (entry) => {
    if (entry === undefined) return;
    branchName.value = '';
    branchPreflight.value = undefined;
    void nextTick(form.reset);
  },
);

watch(branchName, async (name) => {
  const entry = props.branchTarget;
  const trimmed = name.trim();
  if (entry === undefined || trimmed === '') {
    branchPreflight.value = undefined;
    return;
  }
  const token = ++previewToken;
  const result = await props.ops.previewStashBranch(entry, trimmed);
  // Guard: a slow, stale response must not clobber a newer preview.
  if (token === previewToken) branchPreflight.value = result;
});

const branchNameLocalError = computed(() => {
  if (branchName.value.trim() === '') return undefined;
  const { valid, error } = validateRefName(branchName.value.trim());
  return valid || error === undefined ? undefined : renderText(error);
});

const form = useFormErrors({
  branch: {
    value: () => branchName.value,
    error: () => branchNameLocalError.value ?? branchPreflight.value?.name.error ?? null,
  },
});

/** Only an invalid, taken or empty name blocks submit; a `blocked` checkout still lets the branch
 * be created. */
const canSubmitBranch = computed(
  () =>
    branchName.value.trim() !== '' &&
    branchNameLocalError.value === undefined &&
    branchPreflight.value !== undefined &&
    branchPreflight.value.verdict !== 'invalidName',
);

function cancelBranch(): void {
  emit('close');
}

async function submitBranch(): Promise<void> {
  const entry = props.branchTarget;
  if (entry === undefined || !canSubmitBranch.value) return;
  const result = await props.ops.runStashBranch(entry, branchName.value.trim());
  if (!result.ok) return;
  emit('close');
}

// mode-dispatched title / close for the shared dialog shell

const title = computed(() => {
  if (mode.value === 'create') return t('git.toolbar.stash.tooltip');
  if (mode.value === 'branch') return t('git.dialog.stash.branch.title');
  return '';
});

// Template literal braces would read as a Vue mustache delimiter; build it here.
function stashRef(index: number | string): string {
  return `stash@{${index}}`;
}

function onClose(): void {
  if (mode.value === 'create') cancelCreate();
  else if (mode.value === 'branch') cancelBranch();
}
</script>

<template>
  <Dialog :open="active" @update:open="(v) => !v && onClose()">
    <DialogContent
      :aria-describedby="undefined"
      size="md"
      :dirty="(mode === 'create' && message !== '') || (mode === 'branch' && branchName !== '')"
    >
      <DialogHeader>
        <DialogTitle>{{ title }}</DialogTitle>
      </DialogHeader>
      <DialogBody>
        <template v-if="mode === 'create'">
          <Field>
            <FieldLabel :for="messageId">{{ t('git.dialog.stash.message.label') }}</FieldLabel>
            <Input
              :id="messageId"
              v-model="message"
              type="text"
              class="w-full"
              :placeholder="t('git.dialog.stash.message.placeholder')"
            />
          </Field>
          <Field orientation="horizontal">
            <Checkbox :id="untrackedId" v-model="includeUntracked" />
            <FieldLabel :for="untrackedId">
              <CatalogText k="git.dialog.stash.untracked.label">
                <template #flag
                  ><code class="font-data" data-testid="checkbox-code">-u</code></template
                >
              </CatalogText>
            </FieldLabel>
          </Field>
          <Field orientation="horizontal">
            <Checkbox :id="keepIndexId" v-model="keepIndex" />
            <FieldLabel :for="keepIndexId">
              <CatalogText k="git.dialog.stash.keepIndex.label">
                <template #flag
                  ><code class="font-data" data-testid="checkbox-code">--keep-index</code></template
                >
              </CatalogText>
            </FieldLabel>
          </Field>
          <FieldDescription v-if="pathspec.length > 0">
            {{ t('git.dialog.stash.pathspec.hint', { count: pathspec.length }) }}
          </FieldDescription>
        </template>

        <template v-else-if="mode === 'branch'">
          <FieldDescription>
            <CatalogText
              k="git.dialog.stash.from.label"
              :params="{ message: branchTarget?.message ?? '' }"
            >
              <template #stash
                ><Identifier :value="stashRef(branchTarget?.index ?? '')" /></template
              >
            </CatalogText>
          </FieldDescription>
          <Field>
            <FieldLabel :for="branchNameId">{{ t('git.common.branchName.label') }}</FieldLabel>
            <Input
              :id="branchNameId"
              v-model="branchName"
              type="text"
              class="w-full"
              v-bind="form.invalidAttrs('branch')"
            />
            <FieldError v-if="form.errorFor('branch')" :id="form.errorId('branch')">{{
              form.errorFor('branch')
            }}</FieldError>
          </Field>
          <Alert v-if="branchPreflight?.verdict === 'blocked'" variant="warn">
            <AlertDescription>
              {{ t('git.dialog.stash.blocked.hint') }}
            </AlertDescription>
          </Alert>
        </template>
      </DialogBody>

      <DialogFooter>
        <template v-if="mode === 'create'">
          <Button variant="dialog-primary" size="kira-lg" @click="submitCreate">{{
            t('git.toolbar.stash.label')
          }}</Button>
        </template>
        <template v-else-if="mode === 'branch'">
          <Button
            variant="dialog-primary"
            size="kira-lg"
            :disabled="!canSubmitBranch"
            @click="submitBranch"
          >
            {{ t('common.action.create.label') }}
          </Button>
        </template>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
