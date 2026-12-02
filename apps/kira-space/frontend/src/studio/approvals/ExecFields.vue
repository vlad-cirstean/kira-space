<script setup lang="ts">
import type { ExecField } from '@shared/domain/dbmcp';
import CodiconIcon from '@theme/CodiconIcon.vue';
import ClampedContent from '@theme/components/ClampedContent.vue';
import { FieldDescription } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import ApprovalDetailItem from '@workbench/approvals/ApprovalDetailItem.vue';
import ApprovalDetails from '@workbench/approvals/ApprovalDetails.vue';
import { tokenClass } from './execTokens';

// What a command does as labelled, typed fields, like the SQL card: one row per concern, a note under the value
// it explains. The highlighted command line lives only in the raw disclosure.
defineProps<{ fields: readonly ExecField[]; prefix: string }>();

// A note equal to the previous value's note in the same field shows once.
const showNote = (f: ExecField, i: number): boolean =>
  f.values[i]?.note !== '' && f.values[i]?.note !== f.values[i - 1]?.note;
</script>

<template>
  <div :data-testid="`${prefix}-fields`">
    <ApprovalDetails>
      <ApprovalDetailItem
        v-for="f in fields"
        :key="f.field"
        :label="f.label"
        :testid="`${prefix}-field-${f.field}`"
      >
        <ClampedContent :lines="6" :toggle-testid="`${prefix}-field-toggle`">
          <div v-for="(v, i) in f.values" :key="i" class="flex min-w-0 flex-col">
            <div v-if="v.parts.length" class="break-all font-data text-kira-md">
              <template v-for="(tk, j) in v.parts" :key="j"
                ><template v-if="j > 0 && !tk.join">{{ ' ' }}</template
                ><span :class="tokenClass(tk)" :data-token="tk.kind">{{ tk.text }}</span></template
              >
            </div>
            <span v-else class="inline-flex items-center gap-1 text-kira-md" data-token="on">
              <CodiconIcon name="check" :size="12" class="shrink-0" />
              {{ t('studio.dbMcp.approval.exec.flagOn.status') }}
            </span>
            <FieldDescription v-if="showNote(f, i)" :data-testid="`${prefix}-field-note`">{{
              v.note
            }}</FieldDescription>
          </div>
        </ClampedContent>
      </ApprovalDetailItem>
    </ApprovalDetails>
  </div>
</template>
