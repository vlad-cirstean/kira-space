<script setup lang="ts">
import type { HostState, HostView } from '@shared/domain/hosts';
import CodiconIcon from '@theme/CodiconIcon.vue';
import EmptyState from '@theme/components/EmptyState.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@theme/components/ui/dropdown-menu';
import { FieldDescription } from '@theme/components/ui/field';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@theme/components/ui/table';
import { joinSentences, t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import MenuItems from '@workbench/components/MenuItems.vue';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import type { MenuItem } from '@workbench/state/contextMenu';
import { computed, ref } from 'vue';
import HostBuildLog from '../../hosts/HostBuildLog.vue';
import HostEditForm from '../../hosts/HostEditForm.vue';
import HostStateDot from '../../hosts/HostStateDot.vue';
import { HOST_STATE_LABEL } from '../../hosts/hostState';
import { useHostMutations, useHostsQuery } from '../../hosts/queries';
import type { SettingsPaneProps } from './types';

// Own query and actions over HostsService; the settings draft never holds any of this.
defineProps<SettingsPaneProps>();

const hosts = useHostsQuery();
const m = useHostMutations();
const confirmDialogStore = useConfirmDialogStore();

const editing = ref<HostView | 'new' | null>(null);
const logOf = ref<string | null>(null);
// The dialog follows the live row, so a build in progress shows in its state.
const logHost = computed(() => hosts.data.value?.find((h) => h.id === logOf.value));

// One action's failure shows at a time: starting another clears the earlier ones, and the alert
// names the host the action ran on.
const acted = [m.build, m.start, m.stop, m.recreate, m.remove, m.askStopAll];
const actedOn = ref('');
function actOn(h: HostView, mutation: { mutate: (id: string) => void }): void {
  for (const x of acted) x.reset();
  actedOn.value = h.name;
  mutation.mutate(h.id);
}

const failure = computed(
  () => hosts.error.value ?? acted.map((x) => x.error.value).find((e) => e != null) ?? null,
);
const failureText = computed(() =>
  failure.value == null
    ? ''
    : hosts.error.value || !actedOn.value
      ? errorText(failure.value)
      : t('space.settings.hosts.failure.error', {
          name: actedOn.value,
          error: errorText(failure.value),
        }),
);

const STARTABLE: readonly HostState[] = ['absent', 'stopped', 'offline', 'error'];
const STOPPABLE: readonly HostState[] = ['connected', 'reconnecting', 'offline', 'error'];
const BUSY: readonly HostState[] = ['building', 'starting'];

function imageText(h: HostView): string {
  return h.image.kind === 'custom' ? (h.image.base ?? '') : t('space.hosts.image.kiraDev.option');
}

interface Ask {
  title: string;
  message: string;
  confirmLabel: string;
}

// A failure lands on the mutation's own error, shown in the pane alert.
async function confirmThen(ask: Ask, run: () => void): Promise<void> {
  if (await confirmDialogStore.confirm({ ...ask, tone: 'danger' })) run();
}

function itemsOf(h: HostView): MenuItem[] {
  const busy = BUSY.includes(h.state);
  const item = (
    id: string,
    label: string,
    run: () => void | Promise<void>,
    extra: { disabled?: boolean; danger?: boolean } = {},
  ): MenuItem => ({ type: 'item', id, testId: `host-action-${id}`, label, run, ...extra });
  const out: MenuItem[] = [
    item('build', t('space.settings.hosts.action.build.label'), () => actOn(h, m.build), {
      disabled: busy,
    }),
  ];
  if (STARTABLE.includes(h.state))
    out.push(
      item('start', t('common.action.start.label'), () => actOn(h, m.start), {
        disabled: busy,
      }),
    );
  if (STOPPABLE.includes(h.state))
    out.push(
      item('stop', t('common.action.stop.label'), () =>
        confirmThen(
          {
            title: t('space.settings.hosts.stopConfirm.title'),
            message: t('space.settings.hosts.stopConfirm.body', { name: h.name }),
            confirmLabel: t('common.action.stop.label'),
          },
          () => actOn(h, m.stop),
        ),
      ),
    );
  if (h.recreatePending)
    out.push(
      item('recreate', t('space.settings.hosts.action.recreate.label'), () =>
        confirmThen(
          {
            title: t('space.settings.hosts.recreateConfirm.title'),
            message: t('space.settings.hosts.recreateConfirm.body', { name: h.name }),
            confirmLabel: t('space.settings.hosts.recreateConfirm.confirm'),
          },
          () => actOn(h, m.recreate),
        ),
      ),
    );
  if (h.state === 'connected')
    out.push(
      item('stop-work', t('space.settings.hosts.action.stopWork.label'), () =>
        actOn(h, m.askStopAll),
      ),
    );
  out.push(
    item('log', t('space.settings.hosts.action.buildLog.label'), () => {
      logOf.value = h.id;
    }),
    item('edit', t('common.action.edit.label'), () => {
      editing.value = h;
    }),
    item(
      'remove',
      t('common.action.remove.label'),
      () =>
        confirmThen(
          {
            title: t('space.settings.hosts.removeConfirm.title'),
            message: joinSentences(
              t('space.settings.hosts.removeConfirm.body', { name: h.name }),
              t('common.confirm.irreversible.body'),
            ),
            confirmLabel: t('common.action.remove.label'),
          },
          () => actOn(h, m.remove),
        ),
      { danger: true },
    ),
  );
  return out;
}
</script>

<template>
  <div class="contents" v-show="active">
    <FieldDescription>{{ t('space.settings.hosts.description') }}</FieldDescription>
    <FieldDescription>{{ t('space.settings.hosts.signIn.hint') }}</FieldDescription>

    <Alert v-if="failure" variant="error" data-testid="hosts-pane-error"
      ><AlertDescription>{{ failureText }}</AlertDescription></Alert
    >

    <div>
      <Button
        variant="dialog-primary"
        size="kira-lg"
        data-testid="hosts-add"
        @click="editing = 'new'"
      >
        {{ t('space.settings.hosts.add.label') }}
      </Button>
    </div>

    <EmptyState
      v-if="hosts.data.value && hosts.data.value.length === 0"
      :title="t('space.settings.hosts.empty')"
      icon="vm"
      data-testid="hosts-empty"
    />
    <Table v-else-if="hosts.data.value" data-testid="hosts-table">
      <TableHeader>
        <TableRow class="hover:bg-transparent">
          <TableHead>{{ t('common.field.name.label') }}</TableHead>
          <TableHead>{{ t('common.field.kind.label') }}</TableHead>
          <TableHead>{{ t('space.hosts.field.image.label') }}</TableHead>
          <TableHead>{{ t('space.hosts.field.runner.label') }}</TableHead>
          <TableHead>{{ t('common.field.status.label') }}</TableHead>
          <TableHead />
        </TableRow>
      </TableHeader>
      <TableBody>
        <TableRow v-for="h in hosts.data.value" :key="h.id" :data-testid="`host-row-${h.id}`">
          <TableCell data-testid="host-name">{{ h.name }}</TableCell>
          <TableCell>{{ t('common.product.docker.label') }}</TableCell>
          <TableCell class="font-data" data-testid="host-image">{{ imageText(h) }}</TableCell>
          <TableCell class="font-data" data-testid="host-runner">{{ h.runnerVersion }}</TableCell>
          <TableCell :data-state="h.state" :data-host-state="h.state" data-testid="host-state">
            <span class="inline-flex items-center gap-1.5">
              <HostStateDot :state="h.state" />
              {{ t(HOST_STATE_LABEL[h.state]) }}
            </span>
            <span
              v-if="h.state === 'error' && h.reason"
              class="block text-kira-sm text-error"
              data-testid="host-reason"
              >{{
                h.reason
              }}</span
            >
            <span
              v-if="h.recreatePending"
              class="block text-kira-sm text-muted-foreground"
              data-testid="host-recreate-pending"
              >{{
                t('space.settings.hosts.recreatePending.status')
              }}</span
            >
          </TableCell>
          <TableCell class="text-right">
            <DropdownMenu>
              <DropdownMenuTrigger as-child>
                <Button
                  type="button"
                  variant="toolbar"
                  size="kira-icon"
                  :aria-label="t('space.settings.hosts.menu.aria', { name: h.name })"
                  :data-testid="`host-menu-${h.id}`"
                >
                  <CodiconIcon name="ellipsis" :size="13" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <MenuItems :items="itemsOf(h)" />
              </DropdownMenuContent>
            </DropdownMenu>
          </TableCell>
        </TableRow>
      </TableBody>
    </Table>

    <HostEditForm
      v-if="editing"
      :host="editing === 'new' ? undefined : editing"
      @close="editing = null"
    />
    <HostBuildLog v-if="logHost" :host="logHost" @close="logOf = null" />
  </div>
</template>
