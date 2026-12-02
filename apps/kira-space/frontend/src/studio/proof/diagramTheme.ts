import { useMutationObserver } from '@vueuse/core';
import { ref } from 'vue';

export interface DiagramTheme {
  text: string;
  mutedText: string;
  border: string;
  surface: string;
  fontFamily: string;
  series: string[];
}

function token(name: string): string {
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return value || 'gray';
}

/** Diagram colours from the app's CSS tokens, read now; recompute after a theme change. */
function diagramTheme(): DiagramTheme {
  return {
    text: token('--kira-fg'),
    mutedText: token('--kira-fg-muted'),
    border: token('--kira-border'),
    surface: token('--kira-bg-elevated'),
    fontFamily: getComputedStyle(document.body).fontFamily,
    series: [
      token('--kira-cat-blue'),
      token('--kira-ok'),
      token('--kira-warn'),
      token('--kira-error'),
      token('--kira-state-on'),
      token('--kira-var-resolved'),
      token('--kira-cat-teal'),
      token('--kira-cat-violet'),
      token('--kira-cat-orange'),
      token('--kira-cat-magenta'),
      token('--kira-cat-olive'),
      token('--kira-cat-cyan'),
    ],
  };
}

/** Reactive theme: refreshes when `<html>` changes its class or style (a theme switch). */
export function useDiagramTheme() {
  const theme = ref<DiagramTheme>(diagramTheme());
  useMutationObserver(
    document.documentElement,
    () => {
      theme.value = diagramTheme();
    },
    { attributes: true, attributeFilter: ['class', 'style', 'data-theme'] },
  );
  return theme;
}
