<script setup lang="ts">
import { moduleShortcut } from '@shared/domain/moduleShortcuts';
import PickerTrigger from '@theme/components/PickerTrigger.vue';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@theme/components/ui/dropdown-menu';
import { t } from '@theme/i18n';
import MenuItems from '@workbench/components/MenuItems.vue';
import type { MenuItem } from '@workbench/state/contextMenu';
import { computed } from 'vue';
import { useVariablesStore } from './state/variables';

const variablesStore = useVariablesStore();

// Right-aligned in the request views' `#toolbar-2` slot, visible with no environments. App-drawn popover anchored `end` (trigger sits at the toolbar's right edge), since each row carries a colour dot.

// Optional tabId, passed by both request views so an incognito tab gets its own in-memory override. environmentIdForTab/selectEnvironmentForTab fall back to the app-wide behaviour for other tabs, and `isIncognito('')` is false, so no tab context needs no branch.
const props = withDefaults(defineProps<{ tabId?: string }>(), { tabId: '' });

const activeEnvironmentId = computed(() => variablesStore.environmentIdForTab(props.tabId));
const activeEnvironment = computed(
  () => variablesStore.environments.find((e) => e.id === activeEnvironmentId.value) ?? null,
);

function selectEnvironment(id: string): void {
  void variablesStore.selectEnvironmentForTab(props.tabId, id);
}

const menuItems = computed<MenuItem[]>(() => [
  {
    type: 'radio',
    id: 'environment',
    value: activeEnvironmentId.value || null,
    items: [
      {
        type: 'option',
        id: 'environment-none',
        testId: 'api-environment-option-none',
        value: null,
        swatch: 'none',
        label: t('studio.api.environments.none.option'),
        run: () => selectEnvironment(''),
      },
      ...variablesStore.environments.map((env) => ({
        type: 'option' as const,
        id: `environment-${env.id}`,
        testId: 'api-environment-option',
        value: env.id,
        swatch: env.color,
        label: env.name,
        run: () => selectEnvironment(env.id),
      })),
    ],
  },
  { type: 'separator' },
  {
    type: 'item',
    id: 'manage',
    testId: 'api-environment-manage',
    label: t('studio.api.environments.manage.label'),
    icon: 'settings-gear',
    shortcut: moduleShortcut('api', 'api.environments'),
    run: () => variablesStore.openEnvironments(),
  },
]);
</script>

<template>
  <DropdownMenu :modal="false">
    <div class="relative flex min-w-0 flex-initial ml-auto">
      <DropdownMenuTrigger as-child>
        <PickerTrigger
          size="kira"
          data-testid="api-environment-select"
          :data-value="activeEnvironmentId"
        >
          {{ activeEnvironment?.name ?? t('studio.api.environments.none.option') }}
        </PickerTrigger>
      </DropdownMenuTrigger>
    </div>
    <DropdownMenuContent align="end" data-testid="api-environment-menu">
      <MenuItems :items="menuItems" />
    </DropdownMenuContent>
  </DropdownMenu>
</template>
