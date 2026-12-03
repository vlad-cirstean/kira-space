<script setup lang="ts">
// Point-anchored singleton menu on DropdownMenuRoot, opened from useContextMenuStore() at (x, y); a
// 0x0 fixed trigger is the virtual anchor.
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@theme/components/ui/dropdown-menu';
import { useContextMenuStore } from '../state/contextMenu';
import MenuItems from './MenuItems.vue';

const contextMenuStore = useContextMenuStore();

function onUpdateOpen(open: boolean): void {
  if (!open) contextMenuStore.closeContextMenu();
}

// reka returns focus to the 0x0 trigger; the element focused before the menu opened gets it, unless
// the item moved focus into a dialog.
function onCloseAutoFocus(event: Event): void {
  event.preventDefault();
  if (!document.activeElement?.closest('[data-slot="dialog-content"]'))
    contextMenuStore.restoreFocus();
  contextMenuStore.runAfterClose();
}
</script>

<template>
  <DropdownMenu :open="contextMenuStore.open" @update:open="onUpdateOpen">
    <DropdownMenuTrigger as-child>
      <span
        class="fixed size-0"
        :style="{ left: `${contextMenuStore.x}px`, top: `${contextMenuStore.y}px` }"
        aria-hidden="true"
      />
    </DropdownMenuTrigger>
    <!-- prioritize-position: flip before shift; with a 0x0 point anchor, shift alone clamps
         overflow to zero and flip never reacts. -->
    <DropdownMenuContent
      align="start"
      :side-offset="0"
      prioritize-position
      data-testid="context-menu"
      @close-auto-focus="onCloseAutoFocus"
    >
      <MenuItems :items="contextMenuStore.items" />
    </DropdownMenuContent>
  </DropdownMenu>
</template>
