<script setup lang="ts">
import { t } from '@theme/i18n';
import { computed } from 'vue';

// The one loading motion. `icon` swaps the glyph for an action's icon spinning; `label=""` marks it
// decorative.
const props = withDefaults(
  defineProps<{ size?: 12 | 13 | 24; icon?: 'loading' | 'sync' | 'refresh'; label?: string }>(),
  { size: 13, icon: 'loading', label: () => t('common.state.loading.loading') },
);

// The unlayered `.codicon { font }` rule beats a font-size utility, so size is inline.
const style = computed(() => ({ fontSize: `${props.size}px` }));
</script>

<template>
  <i
    data-slot="spinner"
    data-spinning="true"
    :class="`codicon codicon-${icon} shrink-0 animate-spin`"
    :style="style"
    :role="label ? 'status' : undefined"
    :aria-label="label || undefined"
    :aria-hidden="label ? undefined : 'true'"
  />
</template>
