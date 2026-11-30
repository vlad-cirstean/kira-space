<script setup lang="ts">
import { hueOfName } from '@theme/colour';
import ColourChip from '@workbench/components/ColourChip.vue';
import { computed } from 'vue';
import { useRepoLinksStore } from '../../repo/state/repoLinks';

// A repo's nickname as a chip on the repo's own band, so a repo reads the same on every surface.
const props = defineProps<{ codeRepoId: string; label: string }>();
const repoLinks = useRepoLinksStore();
const hue = computed(() => hueOfName(repoLinks.repoColorOf(props.codeRepoId)));
</script>

<template>
  <ColourChip :hue="hue" data-testid="ade-repo-tag">{{ label }}</ColourChip>
</template>
