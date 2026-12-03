import { type ClassValue, clsx } from 'clsx';
import { extendTailwindMerge } from 'tailwind-merge';

// tailwind-merge misreads kira scale steps (`text-kira-sm`) as text colours; register the real
// groups from base.css's theme block so they merge against their own scale.
const twMerge = extendTailwindMerge({
  extend: {
    theme: {
      text: [
        'kira-xs',
        'kira-sm',
        'kira-md',
        'kira-lg',
        'kira-xl',
        'kira-touch',
        'graph-xs',
        'graph-sm',
        'graph-md',
        'graph-lg',
      ],
      spacing: [
        'control',
        'control-lg',
        'control-sm',
        'control-inline',
        'row',
        'board-row',
        'bar',
        'graph-row',
        'graph-row-compact',
        'graph-h-xs',
        'titlebar',
        'tabbar',
        'statusbar',
        'titlebar-inset',
        // Unregistered, a static max-w next to it read as a false conflict.
        'completion-max-w',
        'touch',
      ],
      radius: ['kira-sm', 'kira'],
      shadow: ['kira'],
    },
  },
});

export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs));
}
