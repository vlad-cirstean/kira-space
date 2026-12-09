<script setup lang="ts">
import { Field, FieldDescription, FieldLabel } from '@theme/components/ui/field';
import { NativeSelect } from '@theme/components/ui/native-select';
import { t } from '@theme/i18n';
import { computed, useId } from 'vue';
import { HOST_STATE_LABEL, hostLabel, hostLaunchable } from './hostState';
import { useHostsQuery } from './queries';

// Where a new task runs: Local or a Docker host. Hidden until a host exists. A host that
// cannot take the task stays listed, disabled, with its state; `blocked` pins the choice to Local.
const props = defineProps<{ blocked?: string }>();
const host = defineModel<string>({ default: '' });

const hosts = useHostsQuery();
const list = computed(() => hosts.data.value ?? []);
const picked = computed(() => list.value.find((h) => h.id === host.value));
const id = useId();

const hint = computed(() => {
  if (props.blocked) return props.blocked;
  const h = picked.value;
  if (!h) return '';
  if (h.state === 'stopped') return t('space.hosts.picker.stopped.hint', { name: h.name });
  if (h.state === 'absent') return t('space.hosts.picker.absent.hint', { name: h.name });
  return '';
});
</script>

<template>
  <Field v-if="list.length" orientation="responsive">
    <FieldLabel :for="id">{{ t('space.hosts.picker.label') }}</FieldLabel>
    <NativeSelect
      :id="id"
      v-model="host"
      variant="bordered"
      :disabled="!!blocked"
      data-testid="host-picker"
    >
      <option value="">{{ t('common.local.label') }}</option>
      <option
        v-for="h in list"
        :key="h.id"
        :value="h.id"
        :disabled="!hostLaunchable(h.state)"
        :data-testid="`host-picker-${h.name}`"
      >
        {{
          hostLaunchable(h.state)
            ? hostLabel(h)
            : t('common.withDetail.label', {
                first: hostLabel(h),
                second: t(HOST_STATE_LABEL[h.state]),
              })
        }}
      </option>
    </NativeSelect>
    <FieldDescription v-if="hint" data-testid="host-picker-hint">{{ hint }}</FieldDescription>
  </Field>
</template>
