<script setup lang="ts">
import { chipClass } from '@theme/colour';
import { Badge } from '@theme/components/ui/badge';
import { computed } from 'vue';
import { useRepoLinksStore } from '../../repo/state/repoLinks';

// A repo's nickname as a chip in the repo's own colour, so a repo reads the same on every surface.
const props = defineProps<{ codeRepoId: string; label: string }>();
const repoLinks = useRepoLinksStore();
const chip = computed(() => chipClass(repoLinks.repoColorOf(props.codeRepoId)));
</script>

<template>
  <Badge variant="chip" :class="chip" data-testid="ade-repo-tag">{{ label }}</Badge>
</template>
