<script setup lang="ts">
import { Button } from '@theme/components/ui/button';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@theme/components/ui/dialog';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@theme/components/ui/dropdown-menu';
import { Toaster, toast } from '@theme/components/ui/sonner';
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from '@theme/components/ui/tooltip';
import MenuItems from '@workbench/components/MenuItems.vue';
import type { MenuItem, MenuRadioOption } from '@workbench/state/contextMenu';
import { computed, onMounted, reactive } from 'vue';
import GallerySection from '../components/GallerySection.vue';
import { gallery } from '../data';

// The overlay family on the web: a layer opens from a trigger here, where `kira_ui` draws it in
// place. Menu items and radios carry `kira_ui`'s names.
const o = gallery.overlay;
const state = reactive({ sort: o.menu.sort as string | null, hidden: true, sizes: false });
const noop = () => {};
const option = (id: string, label: string, value: string | null): MenuRadioOption =>
  ({
    type: 'option',
    id: `sort-${id}`,
    label,
    value,
    run: () => {
      state.sort = value;
    },
  }) as const;
const items = computed<MenuItem[]>(() => [
  { type: 'label', label: 'Open' },
  { type: 'item', id: 'open', label: 'Open', icon: 'file', run: noop },
  { type: 'item', id: 'rename', label: 'Rename', detail: 'Changes the file on disk', run: noop },
  {
    type: 'item',
    id: 'locked',
    label: 'Delete',
    danger: true,
    disabled: true,
    hint: 'The file is open in a tab.',
    run: noop,
  },
  { type: 'separator' },
  {
    type: 'checkbox',
    id: 'hidden',
    label: 'Show hidden files',
    checked: state.hidden,
    run: () => {
      state.hidden = !state.hidden;
    },
  },
  {
    type: 'checkbox',
    id: 'sizes',
    label: 'Show sizes',
    checked: state.sizes,
    run: () => {
      state.sizes = !state.sizes;
    },
  },
  {
    type: 'radio',
    id: 'sort',
    value: state.sort,
    items: [
      option('name', 'Name', 'name'),
      option('colour', 'Colour', 'colour'),
      option('none', 'None', null),
    ],
  },
  {
    type: 'submenu',
    id: 'copy',
    label: 'Copy as',
    items: [
      { type: 'item', id: 'copy-json', label: 'JSON', run: noop },
      { type: 'item', id: 'copy-csv', label: 'CSV', run: noop },
    ],
  },
]);

const longItems: MenuItem[] = Array.from({ length: 60 }, (_, at) => ({
  type: 'item',
  id: `long-${at + 1}`,
  label: `Row ${at + 1}`,
  run: noop,
}));

onMounted(() => {
  for (const t of o.toasts) {
    const kind = t.kind as 'success' | 'error' | 'loading' | 'warning';
    toast[kind](t.title, {
      duration: Number.POSITIVE_INFINITY,
      description: t.description,
      action: t.action ? { label: t.action, onClick: () => {} } : undefined,
    });
  }
});
</script>

<template>
  <TooltipProvider>
    <div class="flex flex-col gap-3 bg-bg p-3 text-fg" data-testid="gallery-overlay">
      <GallerySection title="Dialog" :width="900" :height="60">
        <div class="flex gap-2">
          <Dialog>
            <DialogTrigger as-child>
              <Button data-testid="gallery-dialog-open" variant="dialog" size="kira">{{
                o.dialog.open
              }}</Button>
            </DialogTrigger>
            <DialogContent data-testid="gallery-dialog" size="sm">
              <DialogHeader><DialogTitle>{{ o.dialog.title }}</DialogTitle></DialogHeader>
              <DialogBody>{{ o.dialog.body }}</DialogBody>
              <DialogFooter>
                <Button data-testid="gallery-dialog-save" variant="dialog-primary" size="kira">{{
                  o.dialog.save
                }}</Button>
              </DialogFooter>
            </DialogContent>
          </Dialog>
          <Dialog>
            <DialogTrigger as-child>
              <Button data-testid="gallery-dialog-danger-open" variant="dialog" size="kira">{{
                o.dialog.openDanger
              }}</Button>
            </DialogTrigger>
            <DialogContent data-testid="gallery-dialog-danger" size="lg" destructive fixed-height>
              <DialogHeader><DialogTitle>{{ o.dialog.title }}</DialogTitle></DialogHeader>
              <DialogBody>{{ o.dialog.body }}</DialogBody>
              <DialogFooter>
                <Button
                  data-testid="gallery-dialog-danger-confirm"
                  variant="dialog-danger"
                  size="kira"
                  >{{
                    o.dialog.save
                  }}</Button
                >
              </DialogFooter>
            </DialogContent>
          </Dialog>
        </div>
      </GallerySection>
      <GallerySection title="ContextMenu" :width="900" :height="60">
        <DropdownMenu>
          <DropdownMenuTrigger as-child>
            <Button data-testid="gallery-context-open" variant="dialog" size="kira">{{
              o.menu.open
            }}</Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent data-testid="gallery-menu">
            <MenuItems :items="items" />
          </DropdownMenuContent>
        </DropdownMenu>
        <DropdownMenu>
          <DropdownMenuTrigger as-child>
            <Button data-testid="gallery-long-menu-open" variant="dialog" size="kira"
              >Open long menu</Button
            >
          </DropdownMenuTrigger>
          <DropdownMenuContent data-testid="gallery-long-menu">
            <MenuItems :items="longItems" />
          </DropdownMenuContent>
        </DropdownMenu>
      </GallerySection>
      <GallerySection title="TooltipCard" :width="900" :height="60">
        <div class="flex gap-2">
          <Tooltip v-for="(tip, i) in o.tooltips" :key="tip.text">
            <TooltipTrigger as-child>
              <Button :data-testid="`gallery-tooltip-${i}`" variant="dialog" size="kira">{{
                tip.text
              }}</Button>
            </TooltipTrigger>
            <TooltipContent data-testid="tooltip">
              <span data-testid="tooltip-text">{{ tip.text }}</span>
              <span v-if="tip.shortcut" data-testid="tooltip-shortcut">{{ tip.shortcut }}</span>
              <span v-if="tip.details" data-testid="tooltip-details">{{ tip.details }}</span>
            </TooltipContent>
          </Tooltip>
        </div>
      </GallerySection>
      <GallerySection title="Toast" :width="900" :height="60"><span /></GallerySection>
      <Toaster />
    </div>
  </TooltipProvider>
</template>
