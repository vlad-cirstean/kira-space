<script setup lang="ts" generic="V extends AgentFileView">
import type { EditorLanguageId } from '@shared/domain/editor';
import { type MessageKey, t } from '@theme/i18n';
import SaveBar from '@workbench/components/SaveBar.vue';
import ConfigFileProblem from '@workbench/config/ConfigFileProblem.vue';
import SaveConflictAlert from '@workbench/config/SaveConflictAlert.vue';
import CodeTextEditor from '@workbench/editor/CodeTextEditor.vue';
import { useShortcut } from '@workbench/shortcuts/useShortcut';
import { type Ref, useTemplateRef } from 'vue';
import { type AgentFileView, useAgentFileEditor } from './useAgentFileEditor';

// One agent config file (context, settings): editor, problem and last-good notes, save bar with
// size, conflict alert. The slots hold what only one file has.
const props = defineProps<{
  query: { data: Ref<V | undefined>; refetch: () => Promise<{ data: V | undefined }> };
  save: { mutateAsync: (args: { text: string; baseHash: string }) => Promise<V> };
  testidPrefix: string;
  language: EditorLanguageId;
  copy: {
    none: MessageKey;
    lastGood: MessageKey;
    applies: MessageKey;
    overSize: MessageKey;
    aria: MessageKey;
  };
}>();
const slots = defineSlots<{
  notes?(props: { view: V }): unknown;
  after?(props: { view: V }): unknown;
  aside?(props: { view: V }): unknown;
}>();

const {
  view,
  draft,
  dirty,
  saving,
  saveError,
  conflict,
  bytes,
  over,
  canSave,
  saveNow,
  discard,
  reload,
  overwrite,
  onInput,
} = useAgentFileEditor(props.query, props.save);

const root = useTemplateRef<HTMLElement>('root');
useShortcut(root, ['form.save'], () => void saveNow());
</script>

<template>
  <div class="min-h-0 flex-1 overflow-auto p-3" :data-testid="testidPrefix">
    <div
      v-if="view"
      ref="root"
      :class="slots.aside ? 'grid grid-cols-1 items-start gap-4 xl:grid-cols-2' : 'max-w-4xl'"
    >
      <div class="flex min-w-0 flex-col gap-3">
        <div
          v-if="!view.exists"
          class="text-kira-sm text-subtle"
          :data-testid="`${testidPrefix}-none`"
        >
          {{ t(copy.none) }}
        </div>
        <ConfigFileProblem v-else :error="view.problem" />
        <div
          v-if="view.lastGood"
          class="text-kira-sm text-subtle"
          :data-testid="`${testidPrefix}-last-good`"
        >
          {{ t(copy.lastGood) }}
        </div>
        <div
          class="flex flex-col gap-1 text-kira-sm text-subtle"
          :data-testid="`${testidPrefix}-note`"
        >
          <span>{{ t(copy.applies) }}</span>
          <slot name="notes" :view="view" />
        </div>
        <div
          v-if="!view.editable"
          class="text-kira-sm text-subtle"
          :data-testid="`${testidPrefix}-read-only`"
        >
          {{ t('common.content.readOnly.hint') }}
        </div>
        <template v-else>
          <CodeTextEditor
            :model-value="draft"
            :language="language"
            :ariaLabel="t(copy.aria)"
            class="h-64"
            :data-testid="`${testidPrefix}-text`"
            @update:model-value="onInput"
            @save="saveNow"
            @submit="saveNow"
          />
          <SaveBar
            shortcut="form.save"
            :dirty="dirty"
            :saving="saving"
            :can-save="canSave"
            :testid-prefix="testidPrefix"
            @save="saveNow"
            @discard="discard"
          >
            <template #start>
              <span :class="over && 'text-error'" :data-testid="`${testidPrefix}-size`">
                {{
                  over
                    ? t(copy.overSize, { max: view.maxBytes })
                    : t('space.ade.agentFile.size.status', { used: bytes, max: view.maxBytes })
                }}
              </span>
            </template>
          </SaveBar>
        </template>
        <SaveConflictAlert
          v-if="saveError"
          :error="saveError"
          :conflict="conflict"
          :testid-prefix="testidPrefix"
          @reload="reload"
          @overwrite="overwrite"
        />
        <slot name="after" :view="view" />
      </div>
      <slot name="aside" :view="view" />
    </div>
  </div>
</template>
