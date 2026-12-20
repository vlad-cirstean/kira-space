<script setup lang="ts">
import type { ApprovalItem } from '@shared/domain/approvals';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { worktreePreparePayloadSchema } from './payload';

const props = defineProps<{ item: ApprovalItem }>();
const payload = computed(() => worktreePreparePayloadSchema.parse(props.item.payload));
</script>

<template>
  <div class="flex flex-col gap-2" data-testid="ade-worktree-prepare-body">
    <p class="text-kira-md text-muted-foreground" data-testid="ade-worktree-prepare-note">
      {{ t('space.ade.taskPanel.reviewNote.body', { owner: payload.owner }) }}
    </p>
    <div
      v-for="r in payload.repos"
      :key="r.repo"
      class="flex min-w-0 flex-col gap-0.5"
      data-testid="ade-worktree-prepare-repo"
    >
      <span class="flex min-w-0 items-baseline gap-2">
        <span class="font-data text-fg">{{ r.repo }}</span>
        <span class="truncate font-data text-muted-foreground">{{ r.branch }}</span>
      </span>
      <code
        class="whitespace-pre-wrap break-all font-data text-kira-sm text-fg"
        data-testid="ade-worktree-prepare-script"
        >{{
          r.script
        }}</code
      >
    </div>
  </div>
</template>
