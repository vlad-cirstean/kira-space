<script setup lang="ts">
import AdeAgentFilePane from '../agents/AdeAgentFilePane.vue';
import AdeSettingsResult from './AdeSettingsResult.vue';
import AdeSettingsSecrets from './AdeSettingsSecrets.vue';
import { useAgentSettings, useSaveAgentSettings } from './queries';

// The agent settings: YAML file every agent Kira starts reads; its secrets and each provider's
// result beside it.
const query = useAgentSettings();
const save = useSaveAgentSettings();
const copy = {
  none: 'space.ade.settings.none.hint',
  lastGood: 'space.ade.settings.lastGood.hint',
  applies: 'space.ade.settings.applies.hint',
  overSize: 'space.ade.settings.overSize.error',
  aria: 'space.ade.settings.field.aria',
} as const;
</script>

<template>
  <AdeAgentFilePane
    :query="query"
    :save="save"
    testid-prefix="ade-settings"
    language="yaml"
    :copy="copy"
  >
    <template #after="{ view }">
      <AdeSettingsSecrets :view="view" />
    </template>
    <template #aside="{ view }">
      <AdeSettingsResult :providers="view.providers" />
    </template>
  </AdeAgentFilePane>
</template>
