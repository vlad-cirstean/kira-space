<script setup lang="ts">
import AdeTagIcon from '@ade/plan/AdeTagIcon.vue';
import { BRANCH_TAG_GLYPH } from '@ade/plan/glyphs';
import PrGlyph from '@ade/pr/PrGlyph.vue';
import { THEME_TONE } from '@ade/tones';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { TONE_TEXT } from '@theme/lib/statusTone';
import type { PhoneBranch } from '../state/usePhoneBoard';
import PhoneSessionsMark from './PhoneSessionsMark.vue';

defineProps<{ branch: PhoneBranch }>();
</script>

<template>
  <li
    class="flex flex-col gap-1 text-kira-sm"
    data-testid="phone-branch"
    :data-branch-id="branch.id"
  >
    <span class="flex min-w-0 items-center gap-2">
      <AdeTagIcon
        :glyph="BRANCH_TAG_GLYPH[branch.tag.kind]"
        :kind="branch.tag.kind"
        :label="branch.tagText"
        :tip="branch.tag.tip"
        :tip-parts="branch.tag.tipParts"
        :tone="branch.tag.tone"
      />
      <span
        class="min-w-0 flex-1 truncate font-data text-kira-md text-fg"
        data-testid="phone-branch-name"
        >{{
          branch.name
        }}</span
      >
      <Badge>{{ branch.repo }}</Badge>
      <PhoneSessionsMark
        v-if="branch.sessions && branch.sessions.state !== 'none'"
        :sessions="branch.sessions"
        testid="phone-branch-sessions"
      />
    </span>
    <span class="flex flex-wrap items-center gap-x-3 gap-y-1 pl-7 text-muted-foreground">
      <span data-testid="phone-branch-tag" :class="TONE_TEXT[THEME_TONE[branch.tag.tone]]">{{
        branch.tagText
      }}</span>
      <span
        v-if="branch.ahead || branch.behind"
        class="font-data"
        data-testid="phone-branch-facts"
        >{{
          t('space.ade.branch.aheadBehind.label', { ahead: branch.ahead, behind: branch.behind })
        }}</span
      >
      <span v-if="branch.remote" data-testid="phone-branch-remote">{{ branch.remote }}</span>
      <span v-if="branch.changes" class="font-data" data-testid="phone-branch-diffstat">{{
        branch.changes
      }}</span>
      <span v-if="branch.pushed" data-testid="phone-branch-pushed">{{
        t('space.ade.artifacts.status.pushed.status')
      }}</span>
      <span v-if="branch.baseInferred" data-testid="phone-branch-inferred">{{
        t('mobile.plan.baseInferred.label', { base: branch.base })
      }}</span>
      <span v-if="branch.dirty" data-testid="phone-branch-dirty">{{
        t('space.ade.agentDialog.riskUncommitted.label', { count: branch.dirty })
      }}</span>
      <PrGlyph
        v-if="branch.pr"
        variant="inline"
        :status="branch.pr"
        :base-ref="branch.pr.baseRef"
        line-prefix="phone-branch-pr"
        testid="phone-branch-pr"
      />
    </span>
  </li>
</template>
