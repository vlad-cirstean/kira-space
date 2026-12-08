<script setup lang="ts">
import { t } from '@theme/i18n';
import AdeAgentFilePane from '../agents/AdeAgentFilePane.vue';
import { useAgentContext, useSaveAgentContext } from './queries';

// The agent context: Markdown every agent Kira starts gets as extra system prompt.
const query = useAgentContext();
const save = useSaveAgentContext();
const copy = {
  none: 'space.ade.context.none.hint',
  lastGood: 'space.ade.context.lastGood.hint',
  applies: 'space.ade.context.applies.hint',
  overSize: 'space.ade.context.overSize.error',
  aria: 'space.ade.context.field.aria',
} as const;
</script>

<template>
  <AdeAgentFilePane
    :query="query"
    :save="save"
    testid-prefix="ade-context"
    language="markdown"
    :copy="copy"
  >
    <template #notes="{ view }">
      <span v-for="label in view.keepsOnResume" :key="label" data-testid="ade-context-resume">{{
        t('space.ade.context.resume.hint', { label })
      }}</span>
    </template>
  </AdeAgentFilePane>
</template>
