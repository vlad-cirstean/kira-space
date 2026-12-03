<script setup lang="ts">
// Text with matches marked: the caller splits it into `parts`; `current` indexes the active match
// (stronger colour); `markClass` replaces the search colours.
defineProps<{
  parts: readonly { text: string; match: boolean }[];
  current?: number;
  markClass?: string;
}>();
</script>

<template>
  <span data-slot="highlighted-text"
    ><template v-for="(part, i) in parts" :key="i"
      ><mark
        v-if="part.match"
        data-testid="match"
        :class="[
          'rounded-kira-sm text-inherit',
          markClass ?? (i === current ? 'bg-search-match-current' : 'bg-search-match'),
        ]"
        >{{
          part.text
        }}</mark
      ><template v-else>{{ part.text }}</template></template
    ></span
  >
</template>
