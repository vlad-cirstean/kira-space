<script setup lang="ts">
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { Checkbox } from '@theme/components/ui/checkbox';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@theme/components/ui/dialog';
import { Field, FieldDescription, FieldError, FieldLabel } from '@theme/components/ui/field';
import {
  TagsInput,
  TagsInputInput,
  TagsInputItem,
  TagsInputItemDelete,
  TagsInputItemText,
} from '@theme/components/ui/tags-input';
import { t } from '@theme/i18n';
import { computed, ref, useId, watch } from 'vue';
import type { ExecTool } from '../../../state/execToolsDomain';
import type { ExecRule } from '../../../state/settingsDomain';
import { isTargetPattern } from './execRules';

// Add or edit one exec rule for one tool. The parent owns the write; this form only builds the rule.
const props = defineProps<{
  tool: ExecTool;
  rule?: ExecRule;
  pending: boolean;
  error: string | null;
}>();
const open = defineModel<boolean>('open', { required: true });
const emit = defineEmits<{ save: [rule: ExecRule] }>();

// Target label, example and hint per CLI; a CLI without an entry falls back on its target kind.
function targetText(): { label: string; example: string; hint: string } {
  switch (props.tool.target === 'host' ? 'curl' : props.tool.binary) {
    case 'docker':
      return {
        label: t('studio.settings.exec.rule.dockerTargets.label'),
        example: t('studio.settings.exec.rule.dockerTargets.example'),
        hint: t('studio.settings.exec.rule.dockerTargets.hint'),
      };
    case 'gh':
      return {
        label: t('common.module.repositories.label'),
        example: t('studio.settings.exec.rule.ghTargets.example'),
        hint: t('studio.settings.exec.rule.ghTargets.hint'),
      };
    case 'git':
      return {
        label: t('common.module.repositories.label'),
        example: t('studio.settings.exec.rule.gitTargets.example'),
        hint: t('studio.settings.exec.rule.gitTargets.hint'),
      };
    case 'curl':
      return {
        label: t('studio.settings.exec.rule.curlTargets.label'),
        example: t('studio.settings.exec.rule.curlTargets.example'),
        hint: t('studio.settings.exec.rule.curlTargets.hint'),
      };
    default:
      return {
        label: t('studio.settings.exec.rule.kubectlTargets.label'),
        example: t('studio.settings.exec.rule.kubectlTargets.example'),
        hint: t('studio.settings.exec.rule.kubectlTargets.hint'),
      };
  }
}

const actionItems = computed(() =>
  (['allow', 'ask', 'deny'] as const).map((a) => ({
    value: a,
    label: t(
      a === 'allow'
        ? 'studio.project.connectionDialog.mcp.allow.label'
        : a === 'ask'
          ? 'studio.project.connectionDialog.mcp.prompt.label'
          : 'common.action.deny.label',
    ),
    testid: `exec-rule-action-${a}`,
  })),
);
const anyVerbId = useId();
const anyEffectId = useId();
const verbsId = useId();
const effectsId = useId();
const action = ref<ExecRule['action']>('allow');
const targets = ref<string[]>([]);
const anyVerb = ref(false);
const verbs = ref<string[]>([]);
const anyEffect = ref(false);
const effects = ref<string[]>([]);

const initial = ref('');
const draftJson = computed(() =>
  JSON.stringify([
    action.value,
    targets.value,
    anyVerb.value,
    verbs.value,
    anyEffect.value,
    effects.value,
  ]),
);
const dirty = computed(() => draftJson.value !== initial.value);

watch(
  open,
  (isOpen) => {
    if (!isOpen) return;
    const r = props.rule;
    action.value = r?.action ?? 'allow';
    targets.value = [...(r?.targets ?? [])];
    anyVerb.value = r ? r.verbs.includes('*') : false;
    verbs.value = r && !anyVerb.value ? [...r.verbs] : [];
    anyEffect.value = r ? r.effects.includes('*') : false;
    effects.value = r && !anyEffect.value ? [...r.effects] : [];
    initial.value = draftJson.value;
  },
  { immediate: true },
);

const badTarget = computed(() => targets.value.find((x) => !isTargetPattern(props.tool, x)));
const valid = computed(
  () =>
    targets.value.length > 0 &&
    targets.value.length <= 50 &&
    !badTarget.value &&
    (anyVerb.value || verbs.value.length > 0) &&
    (anyEffect.value || effects.value.length > 0),
);

function toggle(list: string[], v: string, on: boolean): string[] {
  return on ? [...list, v] : list.filter((x) => x !== v);
}

function onSave(): void {
  if (!valid.value) return;
  emit('save', {
    action: action.value,
    tool: props.tool.binary,
    verbs: anyVerb.value ? ['*'] : props.tool.verbs.filter((v) => verbs.value.includes(v)),
    targets: [...targets.value],
    effects: anyEffect.value ? ['*'] : props.tool.effects.filter((e) => effects.value.includes(e)),
  });
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent size="lg" :dirty="dirty" data-testid="exec-rule-dialog">
      <DialogHeader close-testid="exec-rule-close">
        <DialogTitle>{{
          t('studio.settings.exec.rule.dialog.title', { tool: tool.label })
        }}</DialogTitle>
      </DialogHeader>
      <DialogBody>
        <Field>
          <FieldLabel>{{ t('studio.settings.exec.rule.action.label') }}</FieldLabel>
          <SecondaryTabs
            v-model="action"
            variant="choice"
            size="kira-lg"
            :aria-label="t('studio.settings.exec.rule.action.label')"
            :items="actionItems"
            data-testid="exec-rule-action"
          />
          <FieldDescription data-testid="exec-rule-action-hint">{{
            t('studio.settings.exec.rule.action.hint')
          }}</FieldDescription>
        </Field>
        <Field>
          <FieldLabel>{{ targetText().label }}</FieldLabel>
          <TagsInput
            v-model="targets"
            add-on-blur
            :aria-invalid="badTarget ? true : undefined"
            data-testid="exec-rule-targets"
          >
            <TagsInputItem v-for="x in targets" :key="x" :value="x">
              <TagsInputItemText />
              <TagsInputItemDelete />
            </TagsInputItem>
            <TagsInputInput
              :placeholder="targetText().example"
              :aria-label="t('studio.settings.exec.rule.targets.aria')"
            />
          </TagsInput>
          <FieldError v-if="badTarget" data-testid="exec-rule-target-error">{{
            t('studio.settings.exec.rule.targetInvalid.error', { target: badTarget })
          }}</FieldError>
          <FieldDescription data-testid="exec-rule-target-forms">{{
            targetText().hint
          }}</FieldDescription>
        </Field>
        <Field>
          <FieldLabel>{{ t('studio.settings.exec.rule.verbs.label') }}</FieldLabel>
          <div class="flex flex-wrap gap-x-3 gap-y-1.5">
            <Field v-for="v in tool.verbs" :key="v" orientation="horizontal" class="w-auto">
              <Checkbox
                :id="`${verbsId}-${v}`"
                :model-value="verbs.includes(v)"
                :disabled="anyVerb"
                :data-testid="`exec-rule-verb-${v}`"
                @update:model-value="(on) => (verbs = toggle(verbs, v, on === true))"
              />
              <FieldLabel :for="`${verbsId}-${v}`">{{ v }}</FieldLabel>
            </Field>
          </div>
          <Field orientation="horizontal">
            <Checkbox
              :id="anyVerbId"
              :model-value="anyVerb"
              data-testid="exec-rule-any-verb"
              @update:model-value="(v) => (anyVerb = v === true)"
            />
            <FieldLabel :for="anyVerbId">{{
              t('studio.settings.exec.rule.anyVerb.label')
            }}</FieldLabel>
          </Field>
        </Field>
        <Field>
          <FieldLabel>{{ t('studio.settings.exec.rule.effects.label') }}</FieldLabel>
          <div class="flex flex-wrap gap-x-3 gap-y-1.5">
            <Field v-for="e in tool.effects" :key="e" orientation="horizontal" class="w-auto">
              <Checkbox
                :id="`${effectsId}-${e}`"
                :model-value="effects.includes(e)"
                :disabled="anyEffect"
                :data-testid="`exec-rule-effect-${e}`"
                @update:model-value="(on) => (effects = toggle(effects, e, on === true))"
              />
              <FieldLabel :for="`${effectsId}-${e}`">{{ e }}</FieldLabel>
            </Field>
          </div>
          <Field orientation="horizontal">
            <Checkbox
              :id="anyEffectId"
              :model-value="anyEffect"
              data-testid="exec-rule-any-effect"
              @update:model-value="(v) => (anyEffect = v === true)"
            />
            <FieldLabel :for="anyEffectId">{{
              t('studio.settings.exec.rule.anyEffect.label')
            }}</FieldLabel>
          </Field>
        </Field>
        <Alert v-if="error" variant="error" data-testid="exec-rule-error">
          <AlertDescription>{{ error }}</AlertDescription>
        </Alert>
      </DialogBody>
      <DialogFooter>
        <Button
          variant="dialog-primary"
          size="kira-lg"
          :pending="pending"
          :disabled="!valid"
          data-testid="exec-rule-save"
          @click="onSave"
        >
          {{ t('studio.settings.exec.rule.save.label') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
