<script setup lang="ts">
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import { TooltipProvider } from '@theme/components/ui/tooltip';
import LogLines from '@workbench/components/LogLines.vue';
import TabStrip from '@workbench/components/TabStrip.vue';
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
    </div>
  </TooltipProvider>
</template>
