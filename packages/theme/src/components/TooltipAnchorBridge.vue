<script setup lang="ts">
// Bridge onto reka-ui's public `injectTooltipRootContext()` so AttributeTooltip can drive a
// TooltipRoot by hand. Mounted inside <TooltipRoot>; renders nothing.
import { injectTooltipRootContext, useId } from 'reka-ui';

const rootContext = injectTooltipRootContext();
// TooltipTrigger normally assigns this id on first mount; there is none here, so assign it by hand.
rootContext.contentId ||= useId(undefined, 'reka-tooltip-content');

defineExpose({
  contentId: rootContext.contentId,
  onTriggerChange: rootContext.onTriggerChange,
  onTriggerEnter: rootContext.onTriggerEnter,
  onTriggerLeave: rootContext.onTriggerLeave,
  onOpen: rootContext.onOpen,
  onClose: rootContext.onClose,
});
</script>

<template
  ><slot /></template
>
