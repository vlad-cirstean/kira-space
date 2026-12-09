<script setup lang="ts">
import {
  BINDING_ACTIVE,
  BINDING_OFF,
  type Binding,
  environmentStem,
} from '@shared/domain/environments';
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
import { useEnvironmentsStore } from './store';

// One picker over the one environments store. `active` picks the app-wide environment (status bar);
// `binding` picks what a request reads: off, the active one, or one pinned. An incognito tab on the
// active binding picks in memory instead, so its choice never moves the app-wide one.
const props = withDefaults(
  defineProps<{
    mode: 'active' | 'binding';
    tabId?: string;
    binding?: Binding;
    incognito?: boolean;
    side?: 'top' | 'bottom';
  }>(),
  { tabId: '', binding: BINDING_ACTIVE, incognito: false, side: 'bottom' },
);
const emit = defineEmits<{ select: [binding: Binding] }>();

const store = useEnvironmentsStore();

const inMemory = computed(
  () => props.mode === 'binding' && props.incognito && props.binding === BINDING_ACTIVE,
);

// What the trigger shows and what the radio marks.
const shown = computed(() =>
  props.mode === 'active' ? store.active : store.environmentFor(props.binding, props.tabId),
);
const label = computed(() => {
  if (props.mode === 'binding' && props.binding === BINDING_OFF) return t('common.off.status');
  return shown.value?.name ?? t('common.field.noEnvironment.option');
});
const value = computed(() => {
  if (props.mode === 'active') return shown.value?.id ?? null;
  if (inMemory.value) {
    const override = store.overrideFor(props.tabId);
    if (override === undefined) return BINDING_ACTIVE;
    // The store keeps Off as '' (no environment), which its eviction watch leaves alone.
    return override === '' ? BINDING_OFF : override;
  }
  return props.binding;
});

function choose(next: string): void {
  if (props.mode === 'active') {
    void store.setActive(next === '' ? '' : next);
    return;
  }
  if (inMemory.value) {
    store.setOverride(
      props.tabId,
      next === BINDING_ACTIVE ? null : next === BINDING_OFF ? '' : next,
    );
    return;
  }
  emit('select', next);
}

type Option = Extract<MenuItem, { type: 'radio' }>['items'][number];

const options = computed<Option[]>(() => {
  const envs = store.environments.map((env) => ({
    type: 'option' as const,
    id: `environment-${env.id}`,
    testId: 'api-environment-option',
    // An in-memory pick names the row; a pinned binding names the file stem.
    value: props.mode === 'binding' && !inMemory.value ? environmentStem(env) : env.id,
    swatch: env.color,
    label: env.name,
    run: () => choose(props.mode === 'binding' && !inMemory.value ? environmentStem(env) : env.id),
  }));
  if (props.mode === 'active') {
    return [
      {
        type: 'option',
        id: 'environment-none',
        testId: 'api-environment-option-none',
        value: null,
        swatch: 'none',
        label: t('common.field.noEnvironment.option'),
        run: () => choose(''),
      },
      ...envs,
    ];
  }
  const active = store.active;
  return [
    {
      type: 'option',
      id: 'environment-off',
      testId: 'api-environment-option-off',
      value: BINDING_OFF,
      swatch: 'none',
      label: t('common.off.status'),
      run: () => choose(BINDING_OFF),
    },
    {
      type: 'option',
      id: 'environment-active',
      testId: 'api-environment-option-active',
      value: BINDING_ACTIVE,
      swatch: active?.color ?? 'none',
      label: active
        ? t('workbench.environments.picker.active.option', { name: active.name })
        : t('workbench.environments.picker.noneActive.option'),
      run: () => choose(BINDING_ACTIVE),
    },
    { type: 'separator' },
    ...envs,
  ];
});

const menuItems = computed<MenuItem[]>(() => [
  { type: 'radio', id: 'environment', value: value.value, items: options.value },
  { type: 'separator' },
  {
    type: 'item',
    id: 'manage',
    testId: 'api-environment-manage',
    label: t('workbench.environments.manage.label'),
    icon: 'settings-gear',
    shortcut: 'app.environments',
    run: () => store.openEditor(),
  },
]);
</script>

<template>
  <DropdownMenu :modal="false">
    <div class="relative flex min-w-0 flex-initial" :class="mode === 'binding' ? 'ml-auto' : ''">
      <DropdownMenuTrigger as-child>
        <slot name="trigger" :label="label" :value="value ?? ''">
          <PickerTrigger
            size="kira"
            data-testid="api-environment-select"
            :data-value="value ?? ''"
            :aria-label="
              mode === 'binding' ? t('workbench.environments.picker.binding.aria') : undefined
            "
          >
            {{ label }}
          </PickerTrigger>
        </slot>
      </DropdownMenuTrigger>
    </div>
    <DropdownMenuContent
      :align="mode === 'binding' ? 'end' : 'start'"
      :side="side"
      data-testid="api-environment-menu"
    >
      <MenuItems :items="menuItems" />
    </DropdownMenuContent>
  </DropdownMenu>
</template>
