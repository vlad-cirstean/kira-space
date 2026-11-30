<script setup lang="ts">
import type { ScriptRun } from '@shared/domain/scriptRuns';
import type { CustomScript, ScriptFileProblem } from '@shared/domain/scripts';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { bandStyle, hueOfName } from '@theme/colour';
import Spinner from '@theme/components/Spinner.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { rowIndent, rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { computed } from 'vue';
import RunElapsed from './runs/RunElapsed.vue';
import ScriptScheduleLine from './schedule/ScriptScheduleLine.vue';
import SmartBadge from './smart/SmartBadge.vue';

defineOptions({ inheritAttrs: false });
const props = defineProps<{
  script: CustomScript;
  depth: 0 | 1;
  liveRun?: ScriptRun;
  /** The run's file has an error now; the last good version keeps running. */
  problem?: ScriptFileProblem | null;
  selected: boolean;
  /** The script's own tab is still running: the play button shows it instead of starting. */
  live: boolean;
}>();
const emit = defineEmits<{ run: []; open: []; menu: [event: MouseEvent] }>();

const hue = computed(() => hueOfName(props.script.color));

function problemText(): string {
  return t('common.configForm.unreadable.status');
}

function firstLine(command: string): string {
  const [first = '', ...rest] = command.split('\n');
  return rest.length > 0 ? `${first}…` : first;
}
</script>

<template>
  <Tooltip>
    <TooltipTrigger as-child>
      <!-- biome-ignore lint/a11y/useFocusableInteractive: tabindex arrives in $attrs from useListNavigation.rowProps. -->
      <div
        v-bind="$attrs"
        role="treeitem"
        :aria-selected="selected"
        :class="
          cn(
            rowVariants({ layout: 'double', selected, banded: hue !== null }),
            'w-full items-center text-left',
          )
        "
        :style="{ ...rowIndent(depth), ...bandStyle(hue) }"
        :data-hue="hue ?? ''"
        :data-testid="`script-${script.id}`"
        @dblclick="emit('open')"
        @contextmenu.prevent.stop="emit('menu', $event)"
      >
        <div class="flex-1 min-w-0 flex flex-col">
          <span class="flex min-w-0 items-center gap-1">
            <SmartBadge v-if="script.kind === 'smart'" />
            <span class="truncate">{{ script.name }}</span>
            <TextTooltip v-if="script.mcp?.enabled" :text="t('automations.script.mcp.tooltip')"
              ><CodiconIcon
                name="plug"
                :size="12"
                class="shrink-0 text-subtle"
                data-testid="script-mcp-badge"
              /></TextTooltip
            >
            <TextTooltip v-if="problem" :text="problemText()"
              ><CodiconIcon
                name="error"
                :size="12"
                class="shrink-0 text-error"
                data-testid="script-row-problem"
              /></TextTooltip
            >
          </span>
          <span class="truncate text-muted-foreground text-kira-sm">{{
            firstLine(script.command)
          }}</span>
          <ScriptScheduleLine v-if="script.schedule" :script="script" />
        </div>
        <RunElapsed
          v-if="liveRun"
          :run="liveRun"
          class="shrink-0 text-kira-sm text-muted-foreground"
        />
        <span class="flex shrink-0 items-center justify-center" data-testid="script-run-slot">
          <Spinner v-if="liveRun" label="" data-testid="script-running" />
          <TooltipIconButton
            icon="play"
            :label="live ? t('automations.script.showRun.tooltip') : t('common.action.run.label')"
            tabindex="-1"
            data-testid="script-play"
            @click.stop="emit('run')"
            @dblclick.stop
          />
        </span>
      </div>
    </TooltipTrigger>
    <TooltipContent class="whitespace-pre-wrap">{{ script.command }}</TooltipContent>
  </Tooltip>
</template>
