<script setup lang="ts">
import { t } from '@theme/i18n';
import { useRelativeTime } from '@workbench/behaviour/format';
import { computed } from 'vue';
import { activityLabel } from '../activity';
import type { SessionView } from './sessionView';

// Mounted only while the tooltip is open.
const props = defineProps<{ view: SessionView }>();

const ago = useRelativeTime(() => props.view.session.lastActiveAt);
const text = computed(() =>
  t('space.ade.tui.status.label', { activity: activityLabel(props.view.kind), ago: ago.value }),
);
</script>

<template>
  <span data-testid="ade-session-tip">{{ text }}</span>
</template>
