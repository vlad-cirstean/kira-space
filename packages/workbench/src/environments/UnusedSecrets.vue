<script setup lang="ts">
import SectionHeading from '@theme/components/SectionHeading.vue';
import { t } from '@theme/i18n';
import ConfigSecretsSection, {
  type ConfigSecretRow,
} from '@workbench/config/ConfigSecretsSection.vue';
import { computed } from 'vue';
import { useConfig, useDeleteSecret, useSetSecret } from './queries';

// Saved secrets no file references, listed for deletion; the shared section owns list and dialogs.
const config = useConfig();
const setSecret = useSetSecret();
const deleteSecret = useDeleteSecret();

const unused = computed(() => (config.data.value?.secrets ?? []).filter((s) => !s.referenced));
const secrets = computed<ConfigSecretRow[]>(() => unused.value);
// A name in both namespaces lists twice; the first match acts, the other follows once it is gone.
const ownerOf = (name: string) => unused.value.find((s) => s.name === name)?.owner ?? 'api';
const storage = computed(() => config.data.value?.storage ?? null);
</script>

<template>
  <ConfigSecretsSection
    v-if="secrets.length > 0"
    :secrets="secrets"
    :storage="storage"
    :set-secret="
      (name, value) =>
        setSecret
          .mutateAsync({ owner: ownerOf(name), name, value })
          .then(() => undefined)
          .finally(setSecret.reset)
    "
    :delete-secret="
      (name) => deleteSecret.mutateAsync({ owner: ownerOf(name), name }).then(() => undefined)
    "
    testid-prefix="api-secret"
  >
    <template #title
      ><SectionHeading
        flush
        :label="t('workbench.environments.variables.unusedSecrets.title')"
      /></template
    >
  </ConfigSecretsSection>
</template>
