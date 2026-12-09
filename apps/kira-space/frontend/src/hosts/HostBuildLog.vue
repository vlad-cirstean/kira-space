<script setup lang="ts">
import type { HostView } from '@shared/domain/hosts';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from '@theme/components/ui/dialog';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { useHostBuildLog } from './queries';

// The newest build output of one host; it follows the build while the image builds.
const props = defineProps<{ host: HostView }>();
const emit = defineEmits<{ close: [] }>();

const log = useHostBuildLog(
  () => props.host.id,
  () => props.host.state === 'building',
);
const text = computed(() => log.data.value ?? '');
</script>

<template>
  <Dialog :open="true" @update:open="(v) => !v && emit('close')">
    <DialogContent size="lg" data-testid="host-build-log">
      <DialogHeader close-testid="host-build-log-close">
        <DialogTitle>{{ t('space.hosts.buildLog.title') }}</DialogTitle>
      </DialogHeader>
      <DialogBody>
        <pre
          v-if="text"
          class="m-0 max-h-96 overflow-auto font-data text-kira-sm whitespace-pre-wrap"
          data-testid="host-build-log-text"
        >{{ text }}</pre>
        <p v-else class="m-0 text-muted-foreground" data-testid="host-build-log-empty">
          {{ t('space.hosts.buildLog.empty') }}
        </p>
      </DialogBody>
    </DialogContent>
  </Dialog>
</template>
