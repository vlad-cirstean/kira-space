<script setup lang="ts">
import ResetToDefaultButton from '@theme/components/ResetToDefaultButton.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Button } from '@theme/components/ui/button';
import { Field, FieldContent, FieldDescription, FieldLabel } from '@theme/components/ui/field';
import { NativeSelect } from '@theme/components/ui/native-select';
import { Switch } from '@theme/components/ui/switch';
import { t } from '@theme/i18n';
import { useAgentInfo, useAgentList } from '@workbench/agent/agentInfo';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { computed, useId } from 'vue';
import { control } from '../../bridge/control';
import type { Settings } from '../../state/settingsDomain';
import type { SettingsPaneProps } from './types';

// Independent of the title bar's keep-awake button: either source holds the assertion; edits go
// through the draft/Save flow.
const props = defineProps<SettingsPaneProps>();
const switchId = useId();
const { info } = useAgentInfo();
const { list } = useAgentList();
const providerId = useId();

type NotifyLeaf =
  | 'notifyEnabled'
  | 'notifyOnFinished'
  | 'notifyOnNeedsInput'
  | 'notifyOnRunEnded'
  | 'notifyIncludeMessage';

type RuleLeaf = Extract<
  keyof Settings['agent'],
  | 'stopGate'
  | 'confirmTaskCreate'
  | 'rejectStaleDrafts'
  | 'reviewDetailsEdits'
  | 'reviewTaskWrites'
  | 'stepAgentsSpawn'
>;

const rules = computed<{ leaf: RuleLeaf; testid: string; label: string; description: string }[]>(
  () => [
    {
      leaf: 'stopGate',
      testid: 'settings-agent-stop-gate',
      label: t('space.settings.agent.rules.stopGate.label'),
      description: t('space.settings.agent.rules.stopGate.description'),
    },
    {
      leaf: 'confirmTaskCreate',
      testid: 'settings-agent-confirm-task-create',
      label: t('space.settings.agent.rules.confirmTaskCreate.label'),
      description: t('space.settings.agent.rules.confirmTaskCreate.description'),
    },
    {
      leaf: 'rejectStaleDrafts',
      testid: 'settings-agent-reject-stale-drafts',
      label: t('space.settings.agent.rules.rejectStaleDrafts.label'),
      description: t('space.settings.agent.rules.rejectStaleDrafts.description'),
    },
    {
      leaf: 'reviewDetailsEdits',
      testid: 'settings-agent-review-details-edits',
      label: t('space.settings.agent.rules.reviewDetailsEdits.label'),
      description: t('space.settings.agent.rules.reviewDetailsEdits.description'),
    },
    {
      leaf: 'reviewTaskWrites',
      testid: 'settings-agent-review-task-writes',
      label: t('space.settings.agent.rules.reviewTaskWrites.label'),
      description: t('space.settings.agent.rules.reviewTaskWrites.description'),
    },
    {
      leaf: 'stepAgentsSpawn',
      testid: 'settings-agent-step-agents-spawn',
      label: t('space.settings.agent.rules.stepAgentsSpawn.label'),
      description: t('space.settings.agent.rules.stepAgentsSpawn.description'),
    },
  ],
);

// Master first; the rest are disabled while it is off.
const notifyLeaves = computed<{ leaf: NotifyLeaf; testid: string; label: string }[]>(() => [
  {
    leaf: 'notifyEnabled',
    testid: 'settings-agent-notify',
    label: t('space.settings.agent.notify.label'),
  },
  {
    leaf: 'notifyOnFinished',
    testid: 'settings-agent-notify-finished',
    label: t('space.settings.agent.notifyFinished.label'),
  },
  {
    leaf: 'notifyOnNeedsInput',
    testid: 'settings-agent-notify-needs-input',
    label: t('space.settings.agent.notifyNeedsInput.label'),
  },
  {
    leaf: 'notifyOnRunEnded',
    testid: 'settings-agent-notify-run-ended',
    label: t('space.settings.agent.notifyRunEnded.label'),
  },
  {
    leaf: 'notifyIncludeMessage',
    testid: 'settings-agent-notify-include-message',
    label: t('space.settings.agent.notifyIncludeMessage.label'),
  },
]);

// Finished and needs-input notes come from interactive session events.
const shownNotifyLeaves = computed(() =>
  notifyLeaves.value.filter(
    (n) => info.value.hooks || (n.leaf !== 'notifyOnFinished' && n.leaf !== 'notifyOnNeedsInput'),
  ),
);

function setProvider(id: string): void {
  props.draft.agent.provider = id;
}

function setHermetic(on: boolean): void {
  props.draft.agent.hermetic = on;
}

function setNotify(leaf: NotifyLeaf, on: boolean): void {
  props.draft.agent[leaf] = on;
}

function sendTest(): void {
  fireAndForget(control.agentNotifySendTest(), 'agentNotify');
}

function setUsage(on: boolean): void {
  props.draft.agent.usageEnabled = on;
}

function setRule(leaf: RuleLeaf, on: boolean): void {
  props.draft.agent[leaf] = on;
}

function setKeepAwake(on: boolean): void {
  props.draft.agent.keepAwakeWithAgents = on;
}
</script>

<template>
  <div class="contents" v-show="active">
    <Field>
      <div class="flex items-center justify-between gap-1">
        <FieldLabel :for="providerId">{{ t('common.origin.agent.label') }}</FieldLabel>
        <ResetToDefaultButton
          data-testid="settings-reset-agent-provider"
          :at-default="isAtDefault('agent', 'provider')"
          @click="resetLeaf('agent', 'provider')"
        />
      </div>
      <NativeSelect
        :id="providerId"
        variant="bordered"
        data-testid="settings-agent-provider"
        :model-value="draft.agent.provider"
        @update:model-value="(v) => setProvider(String(v))"
      >
        <option
          v-for="e in list"
          :key="e.id"
          :value="e.id"
          :disabled="!e.available && e.id !== draft.agent.provider"
        >
          {{
            e.available
              ? e.productLabel
              : t('space.settings.agent.provider.notFound.label', { agent: e.productLabel })
          }}
        </option>
      </NativeSelect>
      <FieldDescription>
        {{ t('space.settings.agent.provider.description') }}
      </FieldDescription>
    </Field>

    <Field orientation="horizontal">
      <Switch
        :id="`${switchId}-hermetic`"
        :model-value="draft.agent.hermetic"
        data-testid="settings-agent-hermetic"
        @update:model-value="(v) => setHermetic(v === true)"
      />
      <FieldContent>
        <FieldLabel :for="`${switchId}-hermetic`">{{
          t('space.settings.agent.hermetic.label')
        }}</FieldLabel>
        <FieldDescription>
          {{ t('space.settings.agent.hermetic.description') }}
        </FieldDescription>
      </FieldContent>
      <ResetToDefaultButton
        class="ml-auto"
        data-testid="settings-reset-agent-hermetic"
        :at-default="isAtDefault('agent', 'hermetic')"
        @click="resetLeaf('agent', 'hermetic')"
      />
    </Field>

    <Field orientation="horizontal">
      <Switch
        :id="switchId"
        :model-value="draft.agent.keepAwakeWithAgents"
        data-testid="settings-agent-keep-awake"
        @update:model-value="(v) => setKeepAwake(v === true)"
      />
      <FieldContent>
        <FieldLabel :for="switchId">{{ t('space.settings.agent.keepAwake.label') }}</FieldLabel>
        <FieldDescription>
          {{ t('space.settings.agent.keepAwake.description') }}
        </FieldDescription>
      </FieldContent>
      <ResetToDefaultButton
        class="ml-auto"
        data-testid="settings-reset-agent-keepAwakeWithAgents"
        :at-default="isAtDefault('agent', 'keepAwakeWithAgents')"
        @click="resetLeaf('agent', 'keepAwakeWithAgents')"
      />
    </Field>

    <Field
      v-for="n in shownNotifyLeaves"
      :key="n.leaf"
      orientation="horizontal"
      :class="n.leaf === 'notifyEnabled' ? '' : 'pl-4'"
    >
      <Switch
        :id="`${switchId}-${n.leaf}`"
        :model-value="draft.agent[n.leaf]"
        :disabled="n.leaf !== 'notifyEnabled' && !draft.agent.notifyEnabled"
        :data-testid="n.testid"
        @update:model-value="(v) => setNotify(n.leaf, v === true)"
      />
      <FieldContent>
        <FieldLabel :for="`${switchId}-${n.leaf}`">{{ n.label }}</FieldLabel>
        <FieldDescription v-if="n.leaf === 'notifyEnabled'">
          {{ t('space.settings.agent.notify.description') }}
        </FieldDescription>
      </FieldContent>
      <ResetToDefaultButton
        class="ml-auto"
        :data-testid="`settings-reset-agent-${n.leaf}`"
        :at-default="isAtDefault('agent', n.leaf)"
        @click="resetLeaf('agent', n.leaf)"
      />
    </Field>
    <Field>
      <!-- conventions-allow N17: sends a test notification, not an approval -->
      <Button
        variant="dialog"
        size="kira-lg"
        class="self-start"
        :disabled="!draft.agent.notifyEnabled"
        data-testid="settings-agent-notify-test"
        @click="sendTest"
      >
        {{ t('common.sendTest.label') }}
      </Button>
    </Field>

    <Field v-if="info.usage" orientation="horizontal">
      <Switch
        :id="`${switchId}-usage`"
        :model-value="draft.agent.usageEnabled"
        data-testid="settings-agent-usage"
        @update:model-value="(v) => setUsage(v === true)"
      />
      <FieldContent>
        <FieldLabel :for="`${switchId}-usage`">{{
          t('space.settings.agent.usage.label')
        }}</FieldLabel>
        <FieldDescription>
          {{ t('space.settings.agent.usage.description') }}
        </FieldDescription>
      </FieldContent>
      <ResetToDefaultButton
        class="ml-auto"
        data-testid="settings-reset-agent-usageEnabled"
        :at-default="isAtDefault('agent', 'usageEnabled')"
        @click="resetLeaf('agent', 'usageEnabled')"
      />
    </Field>

    <div class="flex flex-col gap-3 border-t pt-4" data-testid="settings-agent-rules">
      <SectionHeading :label="t('space.settings.agent.rules.title')" />
      <Field v-for="r in rules" :key="r.leaf" orientation="horizontal">
        <Switch
          :id="`${switchId}-${r.leaf}`"
          :model-value="draft.agent[r.leaf]"
          :data-testid="r.testid"
          @update:model-value="(v) => setRule(r.leaf, v === true)"
        />
        <FieldContent>
          <FieldLabel :for="`${switchId}-${r.leaf}`">{{ r.label }}</FieldLabel>
          <FieldDescription>
            {{ r.description }}
          </FieldDescription>
        </FieldContent>
        <ResetToDefaultButton
          class="ml-auto"
          :data-testid="`settings-reset-agent-${r.leaf}`"
          :at-default="isAtDefault('agent', r.leaf)"
          @click="resetLeaf('agent', r.leaf)"
        />
      </Field>
    </div>
  </div>
</template>
