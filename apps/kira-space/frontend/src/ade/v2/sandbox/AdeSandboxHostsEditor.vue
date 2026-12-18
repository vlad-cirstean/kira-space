<script setup lang="ts">
import { Button } from '@theme/components/ui/button';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@theme/components/ui/dialog';
import { Field, FieldDescription, FieldError } from '@theme/components/ui/field';
import {
  TagsInput,
  TagsInputInput,
  TagsInputItem,
  TagsInputItemDelete,
  TagsInputItemText,
} from '@theme/components/ui/tags-input';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { storeToRefs } from 'pinia';
import { computed, ref, watch } from 'vue';
import { taskPatch } from '../board/panelFacts';
import { usePlanModel } from '../plan/usePlanModel';
import { useUpdateTask } from '../queries';
import { useAdeSandboxStore } from '../state/adeSandbox';

// The owner's host allowlist for a task's sandbox network. The backend validates the hosts and
// names a bad one in its error.
const store = useAdeSandboxStore();
const { hostsTaskId } = storeToRefs(store);
const { model } = usePlanModel();
const update = useUpdateTask();
const surface = useTaskAction();

const task = computed(() =>
  hostsTaskId.value ? (model.value?.cardFor(hostsTaskId.value)?.task ?? null) : null,
);
const hosts = ref<string[]>([]);

watch(
  hostsTaskId,
  (id) => {
    if (id === null) return;
    surface.reset();
    hosts.value = [...(task.value?.sandbox.hosts ?? [])];
  },
  { immediate: true },
);

const dirty = computed(
  () => hosts.value.join('\n') !== (task.value?.sandbox.hosts ?? []).join('\n'),
);

function setHosts(next: string[]): void {
  hosts.value = next.map((h) => h.trim()).filter((h) => h !== '');
}

async function save(): Promise<void> {
  const cur = task.value;
  if (!cur) return;
  const ok = await surface.run(() =>
    update.mutateAsync({
      taskId: cur.id,
      patch: taskPatch({ sandbox: { ...cur.sandbox, network: 'allowlist', hosts: hosts.value } }),
    }),
  );
  if (ok) store.close();
}
</script>

<template>
  <Dialog :open="hostsTaskId !== null" @update:open="(v) => !v && store.close()">
    <DialogContent size="sm" :dirty="dirty" data-testid="ade-sandbox-hosts-dialog">
      <DialogHeader>
        <DialogTitle>{{ t('space.ade.sandbox.hosts.title') }}</DialogTitle>
      </DialogHeader>
      <DialogBody>
        <Field>
          <TagsInput
            :model-value="hosts"
            add-on-blur
            data-testid="ade-sandbox-hosts-input"
            @update:model-value="(v) => setHosts(v.map(String))"
          >
            <TagsInputItem v-for="h in hosts" :key="h" :value="h">
              <TagsInputItemText />
              <TagsInputItemDelete />
            </TagsInputItem>
            <TagsInputInput
              data-dialog-initial
              :placeholder="t('space.ade.sandbox.hosts.placeholder')"
              :aria-label="t('space.ade.sandbox.hosts.aria')"
            />
          </TagsInput>
          <FieldError v-if="surface.error.value" data-testid="ade-sandbox-hosts-error">{{
            surface.error.value
          }}</FieldError>
          <FieldDescription>{{
            t('space.ade.sandbox.hosts.hint', { host: 'example.com', wildcard: '*.example.com' })
          }}</FieldDescription>
        </Field>
      </DialogBody>
      <DialogFooter>
        <Button
          variant="dialog-primary"
          size="kira-lg"
          :pending="surface.pending.value"
          data-testid="ade-sandbox-hosts-save"
          @click="save"
          >{{
            t('common.action.save.label')
          }}</Button
        >
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
