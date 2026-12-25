<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import DetailHeader from '@theme/components/DetailHeader.vue';
import ResetToDefaultButton from '@theme/components/ResetToDefaultButton.vue';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Button } from '@theme/components/ui/button';
import { PopoverBar } from '@theme/components/ui/popover';
import { TooltipProvider } from '@theme/components/ui/tooltip';
import { rowVariants } from '@theme/lib/rowVariants';
import CopyIconButton from '@workbench/components/CopyIconButton.vue';
import LogLines from '@workbench/components/LogLines.vue';
import PanelBar from '@workbench/components/PanelBar.vue';
import PanelHeader from '@workbench/components/PanelHeader.vue';
import TabStrip from '@workbench/components/TabStrip.vue';
import ToolbarSeparator from '@workbench/components/ToolbarSeparator.vue';
import ViewToolbar from '@workbench/components/ViewToolbar.vue';
import type { TabLike, TabStripHost } from '@workbench/host';
import { computed, reactive } from 'vue';
import GallerySection from '../components/GallerySection.vue';
import GallerySplit from '../components/GallerySplit.vue';
import { gallery } from '../data';

// The panels family: the real TabStrip, tabs and LogLines over the shared data.
interface Doc extends TabLike {
  state: { title: string };
}

const previews = new Set(gallery.tabs.strip.filter((t) => t.preview).map((t) => t.id));

function stripHost(
  docs: Doc[],
  extra: Partial<TabStripHost<string, Doc>> = {},
): TabStripHost<string, Doc> {
  const list = reactive(docs);
  const activeIdByWorkspace = reactive<Record<string, string | null>>({
    main: list.find((d) => d.active)?.id ?? null,
  });
  return {
    activeWorkspace: computed(() => 'main'),
    tabs: {
      activeIdByWorkspace,
      tabsForWorkspace: () => list,
      isPreview: (id) => previews.has(id),
      activateTab(id) {
        for (const doc of list) doc.active = doc.id === id;
        activeIdByWorkspace.main = id;
      },
      closeTab(id) {
        const at = list.findIndex((d) => d.id === id);
        if (at >= 0) list.splice(at, 1);
      },
    },
    kinds: {
      doc: { title: (tab) => tab.state.title, menuExtras: () => [] },
      home: { pinned: true, title: (tab) => tab.state.title, menuExtras: () => [] },
    },
    iconFor: (tab) => ({ codicon: tab.kind === 'home' ? 'home' : 'file' }),
    railColorFor: () => undefined,
    ...extra,
  };
}

const doc = (id: string, title: string, active = false, kind = 'doc'): Doc => ({
  id,
  kind,
  state: { title },
  active,
});

const strip = stripHost(
  gallery.tabs.strip.map((t) => doc(t.id, t.title, t.active, t.pinned ? 'home' : 'doc')),
  {
    tabBadge: (tab) =>
      gallery.tabs.strip.find((t) => t.id === tab.id)?.badge
        ? { icon: 'warning', tooltip: 'Needs attention' }
        : null,
  },
);
const crowded = stripHost(
  Array.from({ length: gallery.tabs.crowded.count }, (_, i) =>
    doc(
      `t${i}`,
      gallery.tabs.crowded.title.replace('{n}', String(i)),
      i === gallery.tabs.crowded.active,
    ),
  ),
);

const selected = reactive({ tab: gallery.tabs.selected });
const logs = gallery.log;
const many = Array.from({ length: logs.many }, (_, i) => ({
  id: i,
  stream: 'stdout',
  text: `line ${i}`,
}));
</script>

<template>
  <TooltipProvider>
    <div class="flex flex-wrap gap-3 bg-bg p-3 text-fg" data-testid="gallery-panels">
      <GallerySection title="Tabs, second selected, third disabled" :width="520" :height="40">
        <div data-testid="gallery-tabs">
          <SecondaryTabs
            v-model="selected.tab"
            :items="
              gallery.tabs.specs.map((spec) => ({
                value: spec.id,
                label: spec.label,
                disabled: spec.disabled,
                testid: 'gallery-tabs-tab',
              }))
            "
          />
        </div>
      </GallerySection>
      <GallerySection
        title="Tab strip, pinned, preview, dirty, rail, badge"
        :width="520"
        :height="40"
      >
        <div data-testid="gallery-tab-strip" class="h-full"><TabStrip :host="strip" /></div>
      </GallerySection>
      <GallerySection title="Tab strip, overflow" :width="520" :height="40">
        <div data-testid="gallery-tab-strip-overflow" class="h-full"
          ><TabStrip :host="crowded" /></div
        >
      </GallerySection>
      <GallerySection title="Split panes, horizontal" :width="520" :height="120">
        <GallerySplit testid="gallery-split-h" axis="x" v-bind="gallery.splits.horizontal" />
      </GallerySection>
      <GallerySection title="Split panes, vertical" :width="520" :height="120">
        <GallerySplit testid="gallery-split-v" axis="y" v-bind="gallery.splits.vertical" />
      </GallerySection>
      <GallerySection
        title="Log lines, ANSI, levels, numbers, timestamps, needle"
        :width="520"
        :height="140"
      >
        <LogLines
          testid="gallery-log"
          :lines="logs.lines"
          show-timestamps
          line-numbers
          levels
          :needle="logs.needle"
          max-height="140px"
        />
      </GallerySection>
      <GallerySection title="Log lines, 300 lines following the tail" :width="520" :height="140">
        <LogLines testid="gallery-log-many" :lines="many" max-height="140px" />
      </GallerySection>
      <GallerySection title="Log lines, truncated" :width="520" :height="100">
        <LogLines testid="gallery-log-truncated" :lines="logs.lines" truncated max-height="100px" />
      </GallerySection>
      <GallerySection title="Log lines, empty" :width="520" :height="60">
        <LogLines testid="gallery-log-empty" :lines="[]" max-height="60px" />
      </GallerySection>
      <GallerySection title="Log lines, error" :width="520" :height="60">
        <LogLines testid="gallery-log-error" :lines="[]" error="Couldn’t load" max-height="60px" />
      </GallerySection>
      <GallerySection title="Toolbar kinds" :width="460" :height="200">
        <div class="flex flex-col gap-0.5">
          <ViewToolbar data-testid="gallery-toolbar">
            Plain
            <div class="ml-auto flex items-center gap-1">
              <TooltipIconButton
                data-testid="gallery-toolbar-refresh"
                icon="refresh"
                label="Refresh"
              />
            </div>
          </ViewToolbar>
          <ViewToolbar
            data-testid="gallery-toolbar-bordered"
            class="border-b border-border bg-progress-fill/12"
          >
            Bordered, banded
          </ViewToolbar>
          <PanelBar data-testid="gallery-toolbar-panel">
            <span>Panel row one</span>
            <span>Panel row two</span>
          </PanelBar>
          <PopoverBar data-testid="gallery-toolbar-popover">
            Popover
            <div class="ml-auto flex items-center gap-1">
              <TooltipIconButton data-testid="gallery-close" icon="close" label="Close" />
            </div>
          </PopoverBar>
        </div>
      </GallerySection>
      <GallerySection title="Tool buttons" :width="460" :height="60">
        <div class="flex items-center gap-1">
          <TooltipIconButton data-testid="gallery-tool" icon="add" label="Add" />
          <TooltipIconButton
            data-testid="gallery-tool-pressed"
            icon="filter"
            label="Filter"
            pressed
          />
          <ResetToDefaultButton data-testid="gallery-reset" />
          <ResetToDefaultButton data-testid="gallery-reset-default" at-default />
          <CopyIconButton data-testid="gallery-copy" text="kira" label="Copy" />
          <ToolbarSeparator visible />
          <ToolbarSeparator />
          <Button
            data-testid="gallery-show-more"
            variant="link"
            size="inline"
            class="h-auto w-full justify-start px-2 py-0.5 text-muted-foreground"
            >Show more</Button
          >
        </div>
      </GallerySection>
      <GallerySection title="Quiet text and separators" :width="460" :height="148">
        <div class="flex flex-col gap-1">
          <div data-testid="gallery-muted" class="text-muted-foreground">Muted</div>
          <div data-testid="gallery-hint" class="text-kira-sm text-subtle">A hint</div>
          <div data-testid="gallery-note" class="text-kira-sm text-warn">A warning</div>
          <div data-testid="gallery-toned" class="text-error">A failure</div>
          <div data-testid="gallery-data" class="font-data">A value</div>
        </div>
      </GallerySection>
      <GallerySection title="Detail header" :width="460" :height="180">
        <DetailHeader
          data-testid="gallery-detail-header"
          title="kira-space"
          title-testid="gallery-detail-header-title"
          icon="repo"
        >
          <template #eyebrow>Repository</template>
          <template #meta>main</template>
          <template #actions>
            <TooltipIconButton
              data-testid="gallery-header-refresh"
              icon="refresh"
              label="Refresh"
            />
          </template>
          <template #description>The title strip of a detail pane.</template>
          <div>Body</div>
        </DetailHeader>
      </GallerySection>
      <GallerySection title="Section headings" :width="460" :height="100">
        <div class="flex flex-col gap-0.5">
          <SectionHeading label="Changes" :count="3" />
          <SectionHeading data-testid="gallery-heading-fold" label="Stashes" collapsible expanded />
          <SectionHeading label="chapter/v0.4.6" data flush>
            <TooltipIconButton data-testid="gallery-heading-add" icon="add" label="Add" />
          </SectionHeading>
        </div>
      </GallerySection>
      <GallerySection title="List rows" :width="460" :height="80">
        <div class="flex flex-col gap-0.5">
          <div
            data-testid="gallery-item"
            :class="[rowVariants({ layout: 'tree', selected: true }), 'h-row gap-1.5 px-2']"
          >
            <CodiconIcon name="file" :size="13" />
            <span class="min-w-0 flex-1 truncate">main.rs</span>
            <span class="text-subtle">2 KB</span>
          </div>
          <div data-testid="gallery-item-action" class="flex h-row items-center gap-1.5 px-2">
            <span class="min-w-0 flex-1 truncate">notes.md</span>
            <TooltipIconButton data-testid="gallery-item-remove" icon="trash" label="Remove" />
          </div>
        </div>
      </GallerySection>
      <GallerySection title="Panel with start slot" :width="460" :height="60">
        <PanelHeader data-testid="gallery-panel-start">
          <template #start>Files</template>
          <span data-testid="gallery-panel-start-title">Changes</span>
        </PanelHeader>
      </GallerySection>
    </div>
  </TooltipProvider>
</template>
