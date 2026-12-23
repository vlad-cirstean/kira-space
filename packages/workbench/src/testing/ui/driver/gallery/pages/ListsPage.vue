<script setup lang="ts">
import BranchPicker from '@workbench/components/pickers/BranchPicker.vue';
import PickerCombobox from '@workbench/components/pickers/PickerCombobox.vue';
import VirtualList from '@workbench/components/VirtualList.vue';
import type { PickerGroup, PickerOption } from '@workbench/lib/pickerOptions';
import { ref } from 'vue';
import GallerySection from '../components/GallerySection.vue';
import GalleryTree from '../components/GalleryTree.vue';
import { gallery } from '../data';

// The lists family: the real VirtualList and PickerCombobox over the shared data.
const rows = (prefix: string, count: number) =>
  Array.from({ length: count }, (_, i) => ({ key: `${prefix}-${i}`, index: i }));
const plain = rows('plain', gallery.list.rows);
const compact = rows('compact', gallery.list.compactRows);
const active = ref<string | null>(null);
const compactActive = ref<string | null>(null);
const popoverChoice = ref<string | null>(null);
const popoverBranches: PickerOption[] = ['main', 'dev'].map((name) => ({
  value: name,
  label: name,
}));

const options: PickerOption[] = Array.from({ length: gallery.combobox.options }, (_, i) => ({
  value: `o${i}`,
  label: `Option ${i}`,
}));
const custom: PickerOption[] = [
  { value: 'a', label: 'alpha', current: true },
  { value: 'b', label: 'beta', disabled: true },
];
const projects: PickerOption[] = gallery.projects.map((p) => ({
  value: p.id,
  label: p.name,
  detail: p.path,
  current: p.current,
}));
const branchGroups: PickerGroup[] = [
  { id: 'local', label: 'Local' },
  { id: 'remote', label: 'Remote' },
];
const branches: PickerOption[] = gallery.branches.map((b) => ({
  value: b.name,
  label: b.name,
  current: b.current,
  group: b.remote ? 'remote' : 'local',
}));
const tooLong = (text: string): string | null =>
  text.length > gallery.combobox.custom.maxLength ? gallery.combobox.custom.tooLong : null;
const none = { loading: false, error: null, recentKey: undefined };
</script>

<template>
  <div class="flex flex-wrap gap-3 bg-bg p-3 text-fg" data-testid="gallery-lists">
    <GallerySection title="List, 200 rows, row 2 disabled">
      <VirtualList
        v-model:active-key="active"
        testid="gallery-list"
        class="h-full"
        :rows="plain"
        :row-height="28"
        :select="(row) => (active = row.key)"
      >
        <template #row="{ row, nav }">
          <div
            v-bind="nav"
            :data-testid="`plain-row-${row.index}`"
            :data-selected="active === row.key"
            role="option"
            :tabindex="nav.tabindex"
            @click="active = row.key"
            @keydown.space.prevent="active = row.key"
            class="flex h-full items-center px-2"
          >
            Item {{ row.index }}
          </div>
        </template>
      </VirtualList>
    </GallerySection>
    <GallerySection title="List, compact density">
      <VirtualList
        v-model:active-key="compactActive"
        testid="gallery-list-compact"
        class="h-full"
        :rows="compact"
        :row-height="22"
      >
        <template #row="{ row, nav }">
          <div
            v-bind="nav"
            :data-testid="`compact-row-${row.index}`"
            class="flex h-full items-center px-2"
          >
            Item {{ row.index }}
          </div>
        </template>
      </VirtualList>
    </GallerySection>
    <GallerySection title="Tree, src open">
      <GalleryTree
        testid="gallery-tree"
        :nodes="gallery.tree.nodes"
        :open="gallery.tree.open"
        :row-height="28"
      />
    </GallerySection>
    <GallerySection title="Tree, collapsed, selection">
      <GalleryTree
        testid="gallery-tree-selected"
        :nodes="gallery.tree.nodes"
        :open="[]"
        :selected="gallery.tree.selected"
        :row-height="28"
      />
    </GallerySection>
    <GallerySection title="Tree, compact density">
      <GalleryTree
        testid="gallery-tree-compact"
        :nodes="gallery.tree.nodes"
        :open="gallery.tree.compactOpen"
        :row-height="22"
      />
    </GallerySection>
    <GallerySection title="Combobox, capped at 5 of 40">
      <PickerCombobox
        testid="gallery-combobox"
        v-bind="none"
        :options="options"
        :step="gallery.combobox.step"
        search-placeholder="Search"
        empty-text=""
      />
    </GallerySection>
    <GallerySection title="Combobox, loading">
      <PickerCombobox
        testid="gallery-combobox-loading"
        :options="[]"
        :loading="true"
        search-placeholder="Search"
        empty-text=""
      />
    </GallerySection>
    <GallerySection title="Combobox, error">
      <PickerCombobox
        testid="gallery-combobox-error"
        :options="[]"
        error="Couldn’t load"
        search-placeholder="Search"
        empty-text=""
      />
    </GallerySection>
    <GallerySection title="Combobox, empty">
      <PickerCombobox
        testid="gallery-combobox-empty"
        :options="[]"
        search-placeholder="Search"
        empty-text="No options"
      />
    </GallerySection>
    <GallerySection title="Combobox, custom entry">
      <PickerCombobox
        testid="gallery-combobox-custom"
        v-bind="none"
        :options="custom"
        search-placeholder="Search"
        empty-text=""
        :custom-label="() => gallery.combobox.custom.label"
        :validate="tooLong"
      />
    </GallerySection>
    <GallerySection title="Project picker">
      <PickerCombobox
        testid="gallery-project-picker"
        v-bind="none"
        :options="projects"
        search-placeholder="Search projects"
        empty-text=""
      />
    </GallerySection>
    <GallerySection title="Branch picker">
      <PickerCombobox
        testid="gallery-branch-picker"
        v-bind="none"
        :options="branches"
        :groups="branchGroups"
        search-placeholder="Search branches"
        empty-text=""
      />
    </GallerySection>
    <GallerySection title="Picker popover">
      <BranchPicker
        v-model="popoverChoice"
        testid="gallery-picker-popover"
        :branches="popoverBranches"
        placeholder="Choose a branch"
        search-placeholder="Search"
      />
    </GallerySection>
  </div>
</template>
