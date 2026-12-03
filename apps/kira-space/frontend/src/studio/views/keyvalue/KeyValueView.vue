<script setup lang="ts">
import type { KeyValueTabRecord } from '../../../state/tabDomain';
import KeyValuePane from '../shared/keyvalue/KeyValuePane.vue';

// MainView.vue keys this by tab.id. Body lives in views/shared/keyvalue/KeyValuePane.vue, shared
// with the browse preview; passing `tab` wraps it in its own ViewChrome.
defineProps<{ tab: KeyValueTabRecord }>();
</script>

<template>
  <div class="h-full flex flex-col min-h-0" data-testid="keyvalue-view" :data-path="tab.path">
    <KeyValuePane :view-key="tab.id" :tab="tab" />
  </div>
</template>
