<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import CodeBlock from '@theme/components/CodeBlock.vue';
import DetailSection from '@theme/components/DetailSection.vue';
import Disclosure from '@theme/components/Disclosure.vue';
import EmptyState from '@theme/components/EmptyState.vue';
import InlineState from '@theme/components/InlineState.vue';
import KeyValueList from '@theme/components/KeyValueList.vue';
import ScriptProgress from '@theme/components/ScriptProgress.vue';
import Spinner from '@theme/components/Spinner.vue';
import StatusDot from '@theme/components/StatusDot.vue';
import { Alert } from '@theme/components/ui/alert';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { Card } from '@theme/components/ui/card';
import { Kbd } from '@theme/components/ui/kbd';
import { Progress } from '@theme/components/ui/progress';
import { Skeleton } from '@theme/components/ui/skeleton';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@theme/components/ui/table';
import ModuleStart from '@workbench/components/ModuleStart.vue';
import QueryState from '@workbench/components/QueryState.vue';
import { ref } from 'vue';
import GallerySection from '../components/GallerySection.vue';
import { gallery } from '../data';

// The controls family: the real buttons, marks, surfaces and disclosure over the shared data. The
// ids are `kira_ui`'s, set here because the web components carry `data-slot` instead.
const c = gallery.controls;
const open = ref(true);
const metaOpen = ref(false);
const started = Date.now() - 4000;

const fakeQuery = (data: string[] | undefined, error?: Error) => ({
  data: ref(data),
  isPending: ref(data === undefined && !error),
  isError: ref(!!error),
  error: ref(error),
  refetch: () => {},
});
const loadingQuery = fakeQuery(undefined);
const emptyQuery = fakeQuery([]);
const failedQuery = fakeQuery(undefined, new Error('No engine yet.'));
</script>

<template>
  <div class="flex flex-col gap-3 bg-bg p-3 text-fg" data-testid="gallery-controls">
    <GallerySection title="kbd, spinner, progress, skeleton" :width="900" :height="80">
      <div class="flex flex-wrap items-center gap-3">
        <Kbd data-testid="kbd">Cmd+K</Kbd>
        <Kbd data-testid="kbd">Esc</Kbd>
        <Spinner data-testid="spinner" :size="12" label="" />
        <Spinner data-testid="spinner" :size="13" icon="sync" label="Syncing" />
        <div v-for="p in c.progress" :key="p" class="w-40">
          <Progress data-testid="progress" :model-value="p" />
        </div>
        <div v-for="tone in ['bg-ok', 'bg-error']" :key="tone" class="w-40">
          <Progress data-testid="progress" :model-value="60" :indicator-class="tone" />
        </div>
        <Skeleton data-testid="skeleton" class="h-3 w-40" />
        <Skeleton data-testid="skeleton" class="size-10" />
      </div>
    </GallerySection>
    <GallerySection title="script_progress" :width="900" :height="70">
      <div class="flex flex-wrap gap-2">
        <div
          v-for="s in ['running', 'ready', 'failed'] as const"
          :key="s"
          class="w-60"
          data-testid="script-progress"
        >
          <ScriptProgress
            data-testid="card"
            :state="s"
            title="Prepare worktree"
            :started-at="started"
            :finished-at="s === 'running' ? null : started + 4000"
            note="Exit code 1"
          />
        </div>
      </div>
    </GallerySection>
    <GallerySection title="action_button: variants" :width="900" :height="60">
      <div class="flex flex-wrap gap-2">
        <Button
          v-for="v in c.variants"
          :key="v"
          :data-testid="`button-${v}`"
          :variant="v as never"
          size="kira-lg"
          >{{
            v
          }}</Button
        >
      </div>
    </GallerySection>
    <GallerySection title="action_button: sizes" :width="900" :height="60">
      <div class="flex flex-wrap gap-2">
        <Button
          v-for="s in c.sizes"
          :key="s"
          :data-testid="`button-size-${s}`"
          variant="dialog"
          :size="s as never"
          >{{
            s
          }}</Button
        >
      </div>
    </GallerySection>
    <GallerySection title="action_button: states" :width="900" :height="60">
      <div class="flex flex-wrap gap-2">
        <Button data-testid="button-icon" variant="toolbar" size="kira"
          ><CodiconIcon name="add" :size="13" />With icon</Button
        >
        <Button data-testid="button-disabled" variant="dialog" size="kira" disabled
          >Disabled</Button
        >
        <Button data-testid="button-pending" variant="dialog-primary" size="kira" pending
          >Saving</Button
        >
      </div>
    </GallerySection>
    <GallerySection title="badge" :width="900" :height="60">
      <div class="flex flex-wrap items-center gap-2">
        <Badge v-for="v in c.badges" :key="v" :data-testid="`badge-${v}`" :variant="v as never">{{
          v === 'count' ? c.countLabel : v
        }}</Badge>
      </div>
    </GallerySection>
    <GallerySection title="status_dot" :width="900" :height="40">
      <div class="flex items-center gap-2">
        <StatusDot v-for="t in c.tones" :key="t" data-testid="status-dot" :tone="t as never" />
        <StatusDot data-testid="status-dot" tone="warn" pulse />
        <StatusDot data-testid="status-dot" tone="ok" label="Running" />
      </div>
    </GallerySection>
    <GallerySection title="card, alert" :width="900" :height="140">
      <div class="flex flex-wrap gap-3">
        <Card v-for="v in c.cards" :key="v" data-testid="card" :variant="v as never" class="w-44">{{
          v
        }}</Card>
        <div v-for="v in c.alerts" :key="v" class="w-64">
          <Alert data-testid="alert" :variant="v as never">{{ v }} alert</Alert>
        </div>
        <div class="w-64">
          <Alert data-testid="alert" :icon="null" strip>Banner strip</Alert>
        </div>
      </div>
    </GallerySection>
    <GallerySection title="empty_state, inline_state" :width="900" :height="200">
      <div class="flex flex-wrap gap-3">
        <div class="w-60">
          <EmptyState
            data-testid="empty-state"
            icon="list-tree"
            :title="c.empty.title"
            :description="c.empty.description"
          >
            <Button data-testid="empty-action" variant="dialog" size="kira">{{
              c.empty.action
            }}</Button>
          </EmptyState>
        </div>
        <div class="w-60">
          <EmptyState data-testid="empty-state" :title="c.empty.loading" loading />
        </div>
        <InlineState kind="empty" data-testid="inline-state">empty</InlineState>
        <InlineState kind="error" data-testid="inline-state">error</InlineState>
      </div>
    </GallerySection>
    <GallerySection title="disclosure, key_value_list" :width="900" :height="160">
      <div class="flex flex-wrap gap-4">
        <Disclosure
          v-model:open="open"
          data-testid="gallery-disclosure"
          :label="c.disclosure.label"
          class="w-56"
        >
          <span>{{ c.disclosure.body }}</span>
        </Disclosure>
        <Disclosure
          v-model:open="metaOpen"
          data-testid="gallery-disclosure-meta"
          :label="c.disclosure.meta"
          meta
          class="w-56"
        />
        <KeyValueList data-testid="key-value-list">
          <template v-for="[ k, v ] in c.keyValue" :key="k">
            <dt>{{ k }}</dt>
            <dd>{{ v }}</dd>
          </template>
        </KeyValueList>
      </div>
    </GallerySection>
    <GallerySection title="table" :width="900" :height="90">
      <Table data-testid="gallery-table" columns>
        <TableHeader>
          <TableRow>
            <TableHead class="w-px">Branch</TableHead>
            <TableHead>State</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          <TableRow>
            <TableCell class="font-data">main</TableCell>
            <TableCell>2 ahead</TableCell>
          </TableRow>
          <TableRow data-state="selected">
            <TableCell class="font-data">chapter/v0.4.6</TableCell>
            <TableCell>clean</TableCell>
          </TableRow>
        </TableBody>
      </Table>
    </GallerySection>
    <GallerySection title="detail_section: flush" :width="900" :height="80">
      <DetailSection data-testid="gallery-flush-detail" title="Flush" flush>Body</DetailSection>
    </GallerySection>
    <GallerySection title="badge: tip, remove" :width="900" :height="50">
      <div class="flex flex-wrap items-center gap-2">
        <Badge data-testid="badge-tip" variant="ok" title="The request succeeded">200 OK</Badge>
        <Badge data-testid="badge-removable" variant="chip"
          >status:open<button
            type="button"
            data-testid="badge-removable-remove"
            aria-label="Remove filter"
          >
            <CodiconIcon name="close" :size="12" /></button
          ></Badge
        >
      </div>
    </GallerySection>
    <GallerySection title="module_start" :width="900" :height="120">
      <ModuleStart
        data-testid="empty-state"
        icon="server"
        title="Docker"
        description="No engine yet."
      />
    </GallerySection>
    <GallerySection title="key_value_row, code_block" :width="900" :height="90">
      <div class="flex flex-wrap gap-4">
        <KeyValueList data-testid="gallery-kv-row" density="approval" columns="approval">
          <dt>Command</dt>
          <dd>git push</dd>
        </KeyValueList>
        <CodeBlock data-testid="gallery-code">{{ 'kubectl get pods\n  -n default' }}</CodeBlock>
      </div>
    </GallerySection>
    <GallerySection title="query_view" :width="900" :height="240">
      <div class="flex flex-wrap gap-4">
        <QueryState :query="loadingQuery" variant="inline" />
        <QueryState :query="emptyQuery" variant="inline">
          <template #empty>
            <InlineState kind="empty" data-testid="gallery-query-empty">No rows</InlineState>
          </template>
        </QueryState>
        <QueryState :query="failedQuery" error-testid="gallery-query-error" />
      </div>
    </GallerySection>
  </div>
</template>
