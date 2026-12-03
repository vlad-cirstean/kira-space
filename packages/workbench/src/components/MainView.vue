<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useWorkbenchHost } from '../host';

// `views[activeTab.kind]` resolves through the provided WorkbenchHost, so this file needs no
// app tab-kind union.
//
// The "no active tab" fallback (the active module's start component) stays out of the host — it's
// App-composition content, not a tab-kind concern — and arrives through the `#empty` slot.
const host = useWorkbenchHost();
// A shell showing something else over this view (full-layout module): kept views stay mounted
// but inactive, the rest unmount.
const props = defineProps<{ suspended?: boolean }>();

// Kinds with `keepMounted` stay mounted (v-show) from first activation until the tab closes or
// `KEPT_MAX` more recently used ones displace it (an evicted view cold-mounts on next activation).
const KEPT_MAX = 4;
const activeTab = computed(() => {
  const id = host.tabs.activeIdByWorkspace[host.activeWorkspace.value];
  return id ? (host.tabs.tabs.find((t) => t.id === id) ?? null) : null;
});

const visited = ref<string[]>([]);
watch(
  activeTab,
  (tab) => {
    if (!tab || !host.kinds[tab.kind]?.keepMounted) return;
    // Most recently used last; the head is the eviction candidate.
    visited.value = [...visited.value.filter((id) => id !== tab.id), tab.id].slice(-KEPT_MAX);
  },
  { immediate: true },
);
watch(
  () => host.tabs.tabs.map((t) => t.id),
  (ids) => {
    visited.value = visited.value.filter((id) => ids.includes(id));
  },
);
const keptTabs = computed(() => host.tabs.tabs.filter((t) => visited.value.includes(t.id)));
</script>

<template>
  <component
    :is="host.views[tab.kind]"
    v-for="tab in keptTabs"
    v-show="tab.id === activeTab?.id"
    :key="tab.id"
    :tab="tab"
    :active="!props.suspended && tab.id === activeTab?.id"
  />
  <component
    :is="host.views[activeTab.kind]"
    v-if="activeTab && !props.suspended && !host.kinds[activeTab.kind]?.keepMounted"
    :key="activeTab.id"
    :tab="activeTab"
  />
  <slot v-if="!activeTab && !props.suspended" name="empty" />
</template>
