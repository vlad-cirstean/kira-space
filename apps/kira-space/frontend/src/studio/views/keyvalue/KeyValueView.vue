<script setup lang="ts">
import type { KeyValueTabRecord } from '../../../state/tabDomain';
import KeyValuePane from '../shared/keyvalue/KeyValuePane.vue';

// MainView.vue keys this component by tab.id.
// The body lives in views/shared/keyvalue/KeyValuePane.vue, shared with the browse split's preview pane; passing `tab` makes it wrap itself in its own ViewChrome.
defineProps<{ tab: KeyValueTabRecord }>();
</script>

<template>
  <div class="h-full flex flex-col min-h-0" data-testid="keyvalue-view" :data-path="tab.path">
    <KeyValuePane :view-key="tab.id" :tab="tab" />
  </div>
</template>
