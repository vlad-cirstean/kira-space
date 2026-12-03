<script setup lang="ts">
import { computed } from 'vue';

// Sample rows at the chosen density; sample data, not wording.
const props = defineProps<{ heightPx: number }>();
const height = computed(() => props.heightPx);
const PREVIEW = {
  idColumn: 'id',
  emailColumn: 'email',
  rows: [
    { id: 'c1d0-88ae', email: 'rowan.brooks@example.com' },
    { id: '7f2b-19cd', email: 'amari.osei@example.com' },
  ],
};
</script>

<template>
  <!-- Cells carry their full style per instance, not stacked same-property utilities: a descendant selector on the head row would outrank the gutter/grow
       cells' color/font-size, and flex-1 would beat flex-basis by source order. Head cells carry no font-data, so they inherit font-family without a class. -->
  <div class="overflow-hidden rounded-kira">
    <div class="flex bg-elevated border-b border-border">
      <span
        class="flex items-center truncate px-2 border-r border-border flex-none basis-9 justify-end text-muted-foreground text-kira-sm bg-elevated"
        :style="{ height: `${height}px` }"
      />
      <span
        class="flex items-center truncate px-2 border-r border-border flex-none basis-37.5 text-muted-foreground text-kira-sm"
        :style="{ height: `${height}px` }"
        >{{
          PREVIEW.idColumn
        }}</span
      >
      <span
        class="flex items-center truncate px-2 border-r border-border flex-1 text-muted-foreground text-kira-sm"
        :style="{ height: `${height}px` }"
        >{{
          PREVIEW.emailColumn
        }}</span
      >
    </div>
    <div class="flex" :style="{ height: `${height}px` }">
      <span
        class="flex items-center truncate px-2 border-r border-border flex-none basis-9 justify-end text-subtle text-kira-sm bg-elevated font-data"
        >1</span
      >
      <span
        class="flex items-center truncate px-2 border-r border-border flex-none basis-37.5 text-fg text-kira-md font-data"
        >{{
          PREVIEW.rows[0].id
        }}</span
      >
      <span
        class="flex items-center truncate px-2 border-r border-border flex-1 text-fg text-kira-md font-data"
        >{{
          PREVIEW.rows[0].email
        }}</span
      >
    </div>
    <div class="flex border-t border-border" :style="{ height: `${height}px` }">
      <span
        class="flex items-center truncate px-2 border-r border-border flex-none basis-9 justify-end text-subtle text-kira-sm bg-elevated font-data"
        >2</span
      >
      <span
        class="flex items-center truncate px-2 border-r border-border flex-none basis-37.5 text-fg text-kira-md font-data"
        >{{
          PREVIEW.rows[1].id
        }}</span
      >
      <span
        class="flex items-center truncate px-2 border-r border-border flex-1 text-fg text-kira-md font-data"
        >{{
          PREVIEW.rows[1].email
        }}</span
      >
    </div>
  </div>
</template>
