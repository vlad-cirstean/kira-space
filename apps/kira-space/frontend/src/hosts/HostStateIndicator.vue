<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Button } from '@theme/components/ui/button';
import {
  Popover,
  PopoverContent,
  PopoverFooter,
  PopoverList,
  PopoverTrigger,
} from '@theme/components/ui/popover';
import { t } from '@theme/i18n';
import { computed, ref } from 'vue';
import { useSettingsStore } from '../state/settings';
import HostStateDot from './HostStateDot.vue';
import { HOST_STATE_LABEL, worstState } from './hostState';
import { useHostsQuery } from './queries';

// Title bar item: shown only while a host exists. The dot is the worst state of all hosts.
const hosts = computed(() => useHostsQuery().data.value ?? []);
const worst = computed(() => worstState(hosts.value.map((h) => h.state)));
const open = ref(false);
const settings = useSettingsStore();

function openSettings(): void {
  open.value = false;
  settings.settingsSection = 'Hosts';
  settings.settingsOpen = true;
}
</script>

<template>
  <Popover v-if="hosts.length > 0" v-model:open="open">
    <TextTooltip :text="t('space.hosts.indicator.tooltip')">
      <PopoverTrigger as-child>
        <Button
          type="button"
          variant="title"
          size="title"
          :aria-label="t('space.hosts.indicator.tooltip')"
          data-testid="host-indicator"
          :data-state="worst"
        >
          <span class="relative inline-flex">
            <CodiconIcon name="vm" :size="16" />
            <HostStateDot :state="worst" class="absolute -right-0.5 -bottom-0.5" />
          </span>
        </Button>
      </PopoverTrigger>
    </TextTooltip>
    <PopoverContent align="end" flush class="w-80" data-testid="host-indicator-menu">
      <PopoverList>
        <div
          v-for="h in hosts"
          :key="h.id"
          class="flex items-center gap-2 px-2 py-1 text-kira-sm"
          :data-testid="`host-indicator-row-${h.id}`"
        >
          <HostStateDot :state="h.state" />
          <span class="min-w-0 flex-1 truncate">{{ h.name }}</span>
          <span class="shrink-0 text-muted-foreground">{{ t(HOST_STATE_LABEL[h.state]) }}</span>
        </div>
      </PopoverList>
      <PopoverFooter>
        <Button
          variant="toolbar"
          size="kira"
          data-testid="host-indicator-settings"
          @click="openSettings"
        >
          <CodiconIcon name="settings-gear" :size="13" />
          {{ t('space.hosts.indicator.openSettings.label') }}
        </Button>
      </PopoverFooter>
    </PopoverContent>
  </Popover>
</template>
