<script setup lang="ts">
import StatusBarBase from '@workbench/components/StatusBar.vue';
import BlameStatusItem from './BlameStatusItem.vue';

// The files windows' bar: blame only. The main window's bar never shows it.
</script>

<template>
  <StatusBarBase>
    <template #left-extra>
      <BlameStatusItem />
    </template>
  </StatusBarBase>
</template>
