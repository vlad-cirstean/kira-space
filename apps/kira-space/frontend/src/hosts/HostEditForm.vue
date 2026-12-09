<script setup lang="ts">
import type { HostFields, HostImageKind, HostView } from '@shared/domain/hosts';
import { HOST_SCRIPT_MAX_BYTES } from '@shared/domain/hosts';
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
import { Field, FieldDescription, FieldLabel } from '@theme/components/ui/field';
import { Input } from '@theme/components/ui/input';
import { NativeSelect } from '@theme/components/ui/native-select';
import { Textarea } from '@theme/components/ui/textarea';
import { t } from '@theme/i18n';
import { useCopy } from '@workbench/behaviour/clipboard';
import { errorText } from '@workbench/bridge/codedError';
import { computed, ref, useId } from 'vue';
import { useHostMutations } from './queries';

// Add a host, or edit one (`host`). The script is shown in full and stored in the image, so it
// carries no secrets; the backend checks every field again.
const props = defineProps<{ host?: HostView }>();
const emit = defineEmits<{ close: [] }>();

const m = useHostMutations();
const { copy } = useCopy();

const name = ref(props.host?.name ?? '');
const kind = ref<HostImageKind>(props.host?.image.kind ?? 'kira-dev');
const base = ref(props.host?.image.base ?? '');
const script = ref(props.host?.image.setupScript ?? '');
const seedDepth = ref(props.host?.seedDepth == null ? '' : String(props.host.seedDepth));

const ids = { name: useId(), kind: useId(), base: useId(), script: useId(), depth: useId() };
const example = computed(() => t('space.hosts.edit.dockerfile.example'));

const depth = computed<number | null>(() => {
  const n = Number(seedDepth.value.trim());
  return seedDepth.value.trim() !== '' && Number.isInteger(n) && n > 0 ? n : null;
});
const depthInvalid = computed(() => seedDepth.value.trim() !== '' && depth.value === null);
const scriptTooLong = computed(() => new Blob([script.value]).size > HOST_SCRIPT_MAX_BYTES);
const valid = computed(
  () =>
    name.value.trim() !== '' &&
    (kind.value === 'kira-dev' || base.value.trim() !== '') &&
    !depthInvalid.value &&
    !scriptTooLong.value,
);

const dirty = computed(
  () =>
    name.value !== (props.host?.name ?? '') ||
    kind.value !== (props.host?.image.kind ?? 'kira-dev') ||
    base.value !== (props.host?.image.base ?? '') ||
    script.value !== (props.host?.image.setupScript ?? '') ||
    seedDepth.value !== (props.host?.seedDepth == null ? '' : String(props.host.seedDepth)),
);
const pending = computed(() => m.add.isPending.value || m.update.isPending.value);
const failure = computed(() => m.add.error.value ?? m.update.error.value);

function fields(): HostFields {
  const image =
    kind.value === 'kira-dev'
      ? { kind: kind.value, setupScript: script.value || undefined }
      : { kind: kind.value, base: base.value.trim(), setupScript: script.value || undefined };
  return { name: name.value.trim(), image, seedDepth: depth.value };
}

async function onSave(): Promise<void> {
  if (props.host) await m.update.mutateAsync({ id: props.host.id, fields: fields() });
  else await m.add.mutateAsync(fields());
  emit('close');
}
</script>

<template>
  <Dialog :open="true" @update:open="(v) => !v && emit('close')">
    <DialogContent size="md" :dirty="dirty" data-testid="host-edit-dialog">
      <DialogHeader close-testid="host-edit-close">
        <DialogTitle>{{
          host ? t('space.hosts.edit.editTitle.title') : t('space.hosts.edit.addTitle.title')
        }}</DialogTitle>
      </DialogHeader>
      <DialogBody>
        <Field>
          <FieldLabel :for="ids.name">{{ t('common.field.name.label') }}</FieldLabel>
          <Input :id="ids.name" v-model="name" data-dialog-initial data-testid="host-edit-name" />
        </Field>
        <Field>
          <FieldLabel :for="ids.kind">{{ t('space.hosts.field.image.label') }}</FieldLabel>
          <NativeSelect
            :id="ids.kind"
            v-model="kind"
            variant="bordered"
            data-testid="host-edit-kind"
          >
            <option value="kira-dev">{{ t('space.hosts.image.kiraDev.option') }}</option>
            <option value="custom">{{ t('space.hosts.image.custom.option') }}</option>
          </NativeSelect>
        </Field>
        <Field v-if="kind === 'custom'">
          <FieldLabel :for="ids.base">{{ t('space.hosts.field.base.label') }}</FieldLabel>
          <Input :id="ids.base" v-model="base" class="font-data" data-testid="host-edit-base" />
          <FieldDescription>{{ t('space.hosts.field.base.hint') }}</FieldDescription>
        </Field>
        <Field>
          <FieldLabel :for="ids.script">{{ t('space.hosts.field.script.label') }}</FieldLabel>
          <Textarea
            :id="ids.script"
            v-model="script"
            rows="6"
            class="font-data"
            data-testid="host-edit-script"
          />
          <FieldDescription>{{ t('space.hosts.field.script.hint') }}</FieldDescription>
        </Field>
        <Field>
          <FieldLabel :for="ids.depth">{{ t('space.hosts.field.seedDepth.label') }}</FieldLabel>
          <Input
            :id="ids.depth"
            v-model="seedDepth"
            inputmode="numeric"
            data-testid="host-edit-seed-depth"
          />
          <FieldDescription>{{ t('space.hosts.field.seedDepth.hint') }}</FieldDescription>
        </Field>
        <FieldDescription v-if="host">{{
          t('space.hosts.edit.imageChange.hint')
        }}</FieldDescription>
        <Alert v-if="failure" variant="error" data-testid="host-edit-error"
          ><AlertDescription>{{ errorText(failure) }}</AlertDescription></Alert
        >
      </DialogBody>
      <DialogFooter>
        <template #start>
          <Button
            variant="link"
            size="inline"
            data-testid="host-edit-copy-example"
            @click="copy(example, { message: t('space.hosts.edit.copied.announce') })"
          >
            {{ t('space.hosts.edit.copyExample.label') }}
          </Button>
        </template>
        <Button
          variant="dialog-primary"
          size="kira-lg"
          :disabled="!valid"
          :pending="pending"
          data-testid="host-edit-save"
          @click="onSave"
        >
          {{ t('common.action.save.label') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
