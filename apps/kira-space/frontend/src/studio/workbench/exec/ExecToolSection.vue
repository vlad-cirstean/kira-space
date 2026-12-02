<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import CodeBlock from '@theme/components/CodeBlock.vue';
import DetailSection from '@theme/components/DetailSection.vue';
import InlineState from '@theme/components/InlineState.vue';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { Card } from '@theme/components/ui/card';
import { Field, FieldDescription, FieldLabel } from '@theme/components/ui/field';
import { type MessageKey, t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import CopyIconButton from '@workbench/components/CopyIconButton.vue';
import { computed, ref } from 'vue';
import { control } from '../../../bridge/control';
import type { ExecTool } from '../../../state/execToolsDomain';
import { useSettingsStore } from '../../../state/settings';
import type { ExecAction, ExecLevels, ExecRule } from '../../../state/settingsDomain';
import ExecReviewSwitches from '../settings/ExecReviewSwitches.vue';
import ExecRuleDialog from './ExecRuleDialog.vue';
import {
  actionLabelKey,
  allowsAnyTarget,
  deniesEverything,
  effectiveLevels,
  runningOS,
} from './execRules';

// One exec CLI: install status and steps, its default per effect and its rules. Each write sends the
// whole new list or map in one settings write, like the other instant settings here.
const props = defineProps<{ tool: ExecTool }>();
const settingsStore = useSettingsStore();

const allRules = computed(() => settingsStore.dbMcp.execRules);
// Index into the global list, so an edit or remove touches the right rule among several tools.
const toolRules = computed(() =>
  allRules.value
    .map((rule, index) => ({ rule, index }))
    .filter((r) => r.rule.tool === props.tool.binary),
);
const levels = computed(() => effectiveLevels(props.tool, settingsStore.dbMcp.execDefaults));

const STATE: Record<string, { tone: 'ok' | 'error'; label: MessageKey }> = {
  ok: { tone: 'ok', label: 'common.installed.label' },
  builtin: { tone: 'ok', label: 'studio.settings.exec.state.builtin.status' },
  notFound: { tone: 'error', label: 'common.cliTool.notFound.status' },
};
const STEP_LABEL: Record<string, MessageKey> = {
  install: 'common.cliTool.step.install.label',
  extension: 'common.cliTool.step.extension.label',
  defaults: 'common.cliTool.step.defaults.label',
  login: 'common.cliTool.step.login.label',
  loginToken: 'common.cliTool.step.loginToken.label',
  check: 'common.cliTool.step.check.label',
};
const state = computed(() => STATE[props.tool.status.kind] ?? STATE.notFound);
const steps = computed(() => {
  const os = runningOS();
  return props.tool.setup.steps.filter((s) => !s.os || s.os === os);
});
const showSetup = computed(() => !props.tool.builtin && props.tool.status.kind !== 'ok');
const details = computed(() =>
  [props.tool.status.version, props.tool.status.path].filter((v): v is string => !!v),
);

const dialogOpen = ref(false);
const editing = ref<number | null>(null);
const editingRule = computed(() =>
  editing.value === null ? undefined : allRules.value[editing.value],
);
const writeRules = useAsyncAction((next: ExecRule[]) =>
  settingsStore.patchSettings({ dbMcp: { execRules: next } }),
);
const removeRule = useAsyncAction((next: ExecRule[]) =>
  settingsStore.patchSettings({ dbMcp: { execRules: next } }),
);
const writeDefaults = useAsyncAction((next: Record<string, ExecLevels>) =>
  settingsStore.patchSettings({ dbMcp: { execDefaults: next } }),
);

function openDialog(index: number | null): void {
  editing.value = index;
  writeRules.reset();
  dialogOpen.value = true;
}
async function onSave(rule: ExecRule): Promise<void> {
  const next = [...allRules.value];
  if (editing.value === null) next.push(rule);
  else next[editing.value] = rule;
  if (await writeRules.run(next)) dialogOpen.value = false;
}
function onRemove(index: number): void {
  removeRule.run(allRules.value.filter((_, i) => i !== index));
}
function setDefault(effect: string, value: unknown): void {
  const action = (value === 'allow' || value === 'deny' ? value : 'ask') as ExecAction;
  writeDefaults.run({
    ...settingsStore.dbMcp.execDefaults,
    [props.tool.binary]: { ...levels.value, [effect]: action },
  });
}
function defaultItems(effect: string) {
  return (['allow', 'ask', 'deny'] as const).map((a) => ({
    value: a,
    label: t(actionLabelKey(a)),
    disabled: writeDefaults.pending.value,
    testid: `settings-exec-default-${props.tool.binary}-${effect}-${a}`,
  }));
}
function ruleTargets(rule: ExecRule): string {
  return rule.targets.join(', ');
}
function openDocs(): void {
  fireAndForget(control.openExternal(props.tool.setup.docsUrl), 'settings.exec');
}
</script>

<template>
  <DetailSection :title="tool.label" :data-testid="`settings-exec-tool-${tool.binary}`">
    <template #actions>
      <Badge :variant="state.tone" :data-testid="`settings-exec-tool-status-${tool.binary}`">
        {{ t(state.label) }}
      </Badge>
    </template>
    <div
      v-if="details.length > 0"
      class="flex flex-wrap gap-x-3 text-kira-sm text-muted-foreground"
      :data-testid="`settings-exec-tool-details-${tool.binary}`"
    >
      <span v-for="d in details" :key="d" class="font-data">{{ d }}</span>
    </div>

    <template v-if="showSetup">
      <Alert
        v-if="tool.status.reason"
        variant="warn"
        :data-testid="`settings-exec-tool-reason-${tool.binary}`"
      >
        {{ tool.status.reason }}
      </Alert>
      <ol class="flex flex-col gap-1.5" :data-testid="`settings-exec-tool-steps-${tool.binary}`">
        <li v-for="(step, i) in steps" :key="i" class="flex flex-col gap-0.5">
          <span class="text-kira-sm text-muted-foreground">
            {{ STEP_LABEL[step.purpose] ? t(STEP_LABEL[step.purpose]) : step.purpose }}
          </span>
          <span class="flex items-center gap-1">
            <CodeBlock class="min-w-0 flex-1">{{ step.command }}</CodeBlock>
            <CopyIconButton
              :text="step.command"
              :label="t('common.copyCommand.label')"
              :data-testid="`settings-exec-tool-copy-${tool.binary}-${step.purpose}`"
            />
          </span>
        </li>
      </ol>
      <div>
        <Button
          variant="link"
          size="inline"
          :data-testid="`settings-exec-tool-docs-${tool.binary}`"
          @click="openDocs"
        >
          {{ t('common.cliTool.docs.label') }}
        </Button>
      </div>
    </template>

    <Field v-for="effect in tool.effects" :key="effect">
      <FieldLabel>{{ t('studio.settings.exec.default.label', { effect }) }}</FieldLabel>
      <SecondaryTabs
        variant="choice"
        size="kira-lg"
        :aria-label="t('studio.settings.exec.default.label', { effect })"
        :model-value="levels[effect as keyof ExecLevels]"
        :items="defaultItems(effect)"
        :data-testid="`settings-exec-default-${tool.binary}-${effect}`"
        @update:model-value="(v) => setDefault(effect, v)"
      />
    </Field>
    <ExecReviewSwitches :tool="tool" />
    <FieldDescription
      v-if="tool.binary === 'curl' && settingsStore.dbMcp.apiApproval === 'never'"
      data-testid="settings-exec-curl-ask-never"
      >{{
        t('studio.settings.exec.curlAskNever.body')
      }}</FieldDescription
    >
    <Alert
      v-if="writeDefaults.error.value"
      variant="error"
      :data-testid="`settings-exec-default-error-${tool.binary}`"
    >
      <AlertDescription>{{ writeDefaults.error.value }}</AlertDescription>
    </Alert>

    <Card v-if="toolRules.length" variant="list">
      <ul
        class="m-0 flex list-none flex-col p-0"
        :data-testid="`settings-exec-rules-${tool.binary}`"
      >
        <li
          v-for="{ rule, index } in toolRules"
          :key="index"
          :class="
            cn(
              rowVariants({ layout: 'double' }),
              'items-center justify-between gap-1.5 whitespace-normal',
            )
          "
          :data-testid="`settings-exec-rule-${tool.binary}`"
        >
          <div class="flex min-w-0 items-center gap-1.5">
            <Badge
              :variant="rule.action === 'allow' ? 'ok' : rule.action === 'deny' ? 'error' : 'warn'"
              >{{
                t(actionLabelKey(rule.action))
              }}</Badge
            >
            <span class="break-all font-data text-kira-md">{{ ruleTargets(rule) }}</span>
            <span class="shrink-0 text-muted-foreground text-kira-md">{{
              rule.verbs.includes('*')
                ? t('studio.settings.exec.rule.anyVerb.label')
                : rule.verbs.join(', ')
            }}</span>
            <span class="shrink-0 text-muted-foreground text-kira-md">{{
              rule.effects.includes('*')
                ? t('studio.settings.exec.rule.anyEffect.label')
                : rule.effects.join(', ')
            }}</span>
          </div>
          <div class="flex shrink-0 items-center gap-0.5">
            <TooltipIconButton
              :icon="ICON.edit"
              :label="t('studio.settings.exec.rule.edit.aria')"
              data-testid="exec-rule-edit"
              @click="openDialog(index)"
            />
            <TooltipIconButton
              :icon="ICON.delete"
              :label="t('studio.project.connectionDialog.removeRule.tooltip')"
              :pending="removeRule.pending.value"
              data-testid="exec-rule-remove"
              @click="onRemove(index)"
            />
          </div>
        </li>
      </ul>
    </Card>
    <InlineState v-else kind="empty" :data-testid="`settings-exec-rules-empty-${tool.binary}`">{{
      t('studio.settings.exec.rules.empty.body')
    }}</InlineState>
    <Alert
      v-if="removeRule.error.value"
      variant="error"
      :data-testid="`settings-exec-rules-error-${tool.binary}`"
    >
      <AlertDescription>{{ removeRule.error.value }}</AlertDescription>
    </Alert>
    <Button
      variant="dialog"
      size="kira-lg"
      class="self-start"
      :data-testid="`settings-exec-rules-add-${tool.binary}`"
      @click="openDialog(null)"
    >
      <CodiconIcon :name="ICON.add" :size="13" />
      {{ t('studio.settings.exec.rules.add.label') }}
    </Button>
    <Alert
      v-if="deniesEverything(tool, allRules, settingsStore.dbMcp.execDefaults)"
      variant="warn"
      :data-testid="`settings-exec-no-allow-${tool.binary}`"
    >
      <AlertDescription>{{
        t('studio.settings.exec.noAllow.body', { tool: tool.label })
      }}</AlertDescription>
    </Alert>
    <Alert
      v-if="allowsAnyTarget(toolRules.map((r) => r.rule))"
      variant="warn"
      :data-testid="`settings-exec-allow-any-${tool.binary}`"
    >
      <AlertDescription>{{ t('studio.settings.exec.allowAny.body') }}</AlertDescription>
    </Alert>
    <ExecRuleDialog
      v-model:open="dialogOpen"
      :tool="tool"
      :rule="editingRule"
      :pending="writeRules.pending.value"
      :error="writeRules.error.value"
      @save="onSave"
    />
  </DetailSection>
</template>
