<script setup lang="ts">
import type { ExecToken } from '@shared/domain/dbmcp';
import { tokenClass } from './execTokens';

// Tokens painted with the theme syntax colours, a space before each token that does not join the previous one.
defineProps<{ tokens: readonly ExecToken[] }>();
</script>

<template>
  <span
    ><template v-for="(tk, i) in tokens" :key="i"
      ><template v-if="i > 0 && !tk.join">{{ ' ' }}</template
      ><span :class="tokenClass(tk)" :data-token="tk.kind">{{ tk.text }}</span></template
    ></span
  >
</template>
