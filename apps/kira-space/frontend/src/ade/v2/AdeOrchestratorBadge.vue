<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Badge } from '@theme/components/ui/badge';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';

defineProps<{ iconOnly?: boolean }>();
</script>

<template>
  <Tooltip>
    <TooltipTrigger as-child>
      <Badge
        variant="info"
        :aria-label="t('space.ade.orchestrator.badge.label')"
        data-testid="ade-orchestrator-badge"
      >
        <CodiconIcon name="organization" :size="12" />
        <template v-if="!iconOnly">{{ t('space.ade.orchestrator.badge.label') }}</template>
      </Badge>
    </TooltipTrigger>
    <TooltipContent>
      <TooltipDetails
        :title="t('space.ade.orchestrator.badge.label')"
        :hint="t('space.ade.orchestrator.badge.tooltip')"
      />
    </TooltipContent>
  </Tooltip>
</template>
