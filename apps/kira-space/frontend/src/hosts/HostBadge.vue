<script setup lang="ts">
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import HostStateDot from './HostStateDot.vue';
import { HOST_STATE_LABEL } from './hostState';
import { useHostOf } from './queries';

// Where a task runs: this computer, or a Docker host with its state. The host is fixed at task
// creation, so a removed host only shows after its tasks are gone.
const props = defineProps<{ hostId?: string }>();

const host = useHostOf(() => props.hostId);
const name = computed(() => host.value?.name ?? t('space.hosts.location.unknown.label'));
const tip = computed(() =>
  host.value
    ? t('space.hosts.location.tooltip', {
        name: name.value,
        state: t(HOST_STATE_LABEL[host.value.state]),
      })
    : '',
);
</script>

<template>
  <Badge v-if="!hostId" variant="default" data-testid="host-badge" data-host="local">{{
    t('space.hosts.location.local.label')
  }}</Badge>
  <TextTooltip v-else :text="tip">
    <Badge variant="default" :data-host="hostId" data-testid="host-badge">
      <HostStateDot v-if="host" :state="host.state" />
      <span class="truncate">{{ name }}</span>
    </Badge>
  </TextTooltip>
</template>
