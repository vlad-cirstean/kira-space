<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { hueOfName } from '@theme/colour';
import BranchChip from '@theme/components/BranchChip.vue';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { FieldError } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import ColourChip from '@workbench/components/ColourChip.vue';
import { computed } from 'vue';
import { useRepoLinksStore } from '../../repo/state/repoLinks';
import { artifactStatusTone } from './artifacts/status';
import AdeLinkRow from './links/AdeLinkRow.vue';
import type { LinkItem } from './links/linkGroups';
import type { HostLinkTarget } from './wire';

const props = defineProps<{
  target: HostLinkTarget | undefined;
  repo: string;
  pending: boolean;
  error: string;
  busy: boolean;
  attach: boolean;
}>();
const emit = defineEmits<{ add: [] }>();

const repoLinks = useRepoLinksStore();
const repoHue = computed(() => hueOfName(repoLinks.repoColorOf(props.target?.codeRepoId ?? '')));

// The pasted target as the row the strip will show once added.
const item = computed<LinkItem | null>(() => {
  const tg = props.target;
  if (!tg) return null;
  const cr = tg.changeRequest;
  const status = cr ? cr.state.toLowerCase() : '';
  return {
    key: cr ? cr.url : tg.branch,
    label: cr ? `#${cr.number} ${cr.title}` : tg.branch,
    title: cr ? cr.title : tg.branch,
    repo: props.repo,
    source: 'host',
    editText: cr ? cr.url : tg.branch,
    url: cr ? cr.url : '',
    kind: cr ? 'changeRequest' : 'branch',
    origin: 'host',
    sessionId: '',
    status: status || undefined,
    tone: status ? artifactStatusTone(status) : undefined,
    face: {
      host: props.repo,
      hostKind: 'repo',
      primary: cr ? cr.title : tg.branch,
      mono: !cr,
      secondary: cr ? `#${cr.number}` : '',
    },
    category: cr ? 'changeRequest' : 'branch',
    tier: 'main',
  };
});
</script>

<template>
  <div class="flex flex-col gap-2 p-2 text-kira-md">
    <span v-if="pending" class="text-muted-foreground" data-testid="ade-link-pending">{{
      t('space.ade.add.link.pending.label')
    }}</span>
    <FieldError v-else-if="error" data-testid="ade-link-error">{{ error }}</FieldError>
    <template v-else-if="target && item">
      <div class="flex min-w-0 items-center gap-1.5" data-testid="ade-link-target">
        <CodiconIcon
          :name="target.changeRequest ? 'git-pull-request' : 'git-branch'"
          :size="12"
          class="shrink-0 text-muted-foreground"
        />
        <ColourChip :hue="repoHue" class="shrink-0 font-medium">{{ repo }}</ColourChip>
        <AdeLinkRow
          :item="item"
          as="span"
          class="max-w-80 flex-1"
          data-testid="ade-link-target-pill"
        />
        <BranchChip v-if="target.changeRequest" :name="target.branch" class="max-w-60 shrink-0" />
        <Badge v-if="target.fork" data-testid="ade-link-fork">{{
          t('space.ade.add.link.fork.label', { owner: target.headOwner })
        }}</Badge>
        <span v-if="target.author" class="truncate text-kira-sm text-muted-foreground">{{
          t('space.ade.add.link.author.label', { author: target.author })
        }}</span>
        <Button
          class="ml-auto shrink-0"
          variant="dialog"
          size="kira"
          :pending="busy"
          :disabled="target.onTaskId !== ''"
          data-testid="ade-link-add"
          @click="emit('add')"
        >
          {{ attach ? t('common.action.attach.label') : t('common.action.add.label') }}
        </Button>
      </div>
      <span v-if="target.onTaskId" class="text-warn" data-testid="ade-link-on-task">{{
        t('space.ade.add.link.onTask.label')
      }}</span>
    </template>
  </div>
</template>
