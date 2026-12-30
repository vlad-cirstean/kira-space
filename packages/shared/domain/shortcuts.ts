export interface Chord {
  key: string;
  cmdOrCtrl?: true;
  ctrl?: true;
  shift?: true;
  alt?: true;
}

/**
 * Where a chord is live. A chord may repeat across scopes, never inside one scope or between
 * `global` and another.
 */
type ShortcutScope =
  | 'global'
  | 'view'
  | 'tree'
  | 'grid'
  | 'form'
  | 'editor'
  | 'list'
  | 'prompt'
  | 'panel';

export interface Binding {
  chord: Chord;
  scope: ShortcutScope;
  mac?: Chord;
}

export const SHORTCUTS = {
  'app.settings': { scope: 'global', chord: { key: ',', cmdOrCtrl: true } },
  'app.new': { scope: 'global', chord: { key: 'N', cmdOrCtrl: true } },
  'app.newAlternate': { scope: 'global', chord: { key: 'N', cmdOrCtrl: true, alt: true } },
  'app.import': { scope: 'global', chord: { key: 'O', cmdOrCtrl: true } },
  'app.checkForUpdates': { scope: 'global', chord: { key: 'U', cmdOrCtrl: true, shift: true } },
  'app.environments': { scope: 'global', chord: { key: 'E', cmdOrCtrl: true, alt: true } },
  'view.toggleProjectPanel': { scope: 'global', chord: { key: 'B', cmdOrCtrl: true } },
  'view.toggleOperationsPanel': { scope: 'global', chord: { key: 'J', cmdOrCtrl: true } },
  'view.commandPalette': { scope: 'global', chord: { key: 'P', cmdOrCtrl: true, shift: true } },
  'view.find': { scope: 'view', chord: { key: 'F', cmdOrCtrl: true } },
  'panel.find': { scope: 'panel', chord: { key: 'F', cmdOrCtrl: true } },
  'view.refresh': { scope: 'view', chord: { key: 'F5' } },
  'view.run': { scope: 'view', chord: { key: 'Return', cmdOrCtrl: true } },
  'view.runAll': { scope: 'view', chord: { key: 'Return', cmdOrCtrl: true, shift: true } },
  'view.format': { scope: 'view', chord: { key: 'F', shift: true, alt: true } },
  'view.explain': { scope: 'view', chord: { key: 'X', cmdOrCtrl: true, shift: true } },
  'api.copyAsCurl': { scope: 'view', chord: { key: 'C', cmdOrCtrl: true, shift: true } },
  'api.editRaw': { scope: 'view', chord: { key: 'E', cmdOrCtrl: true, shift: true } },
  'data.filterColumns': { scope: 'view', chord: { key: 'F', cmdOrCtrl: true, shift: true } },
  'tab.next': { scope: 'global', chord: { key: 'Tab', ctrl: true } },
  'tab.prev': { scope: 'global', chord: { key: 'Tab', ctrl: true, shift: true } },
  'tab.close': { scope: 'global', chord: { key: 'W', cmdOrCtrl: true } },
  'window.new': { scope: 'global', chord: { key: 'N', cmdOrCtrl: true, shift: true } },
  'window.close': { scope: 'global', chord: { key: 'W', cmdOrCtrl: true, shift: true } },

  'review.nextUnreviewed': { scope: 'view', chord: { key: 'F8', alt: true } },
  'review.previousUnreviewed': { scope: 'view', chord: { key: 'F8', alt: true, shift: true } },

  'ade.reviewCode': { scope: 'global', chord: { key: 'R', cmdOrCtrl: true, shift: true } },
  'ade.toggleTaskPanel': { scope: 'global', chord: { key: 'B', cmdOrCtrl: true, alt: true } },

  'grid.copy': { scope: 'grid', chord: { key: 'C', cmdOrCtrl: true } },
  'grid.paste': { scope: 'grid', chord: { key: 'V', cmdOrCtrl: true } },
  'grid.edit': { scope: 'grid', chord: { key: 'Return' } },
  'grid.rename': { scope: 'grid', chord: { key: 'F2' } },
  'grid.duplicateRows': { scope: 'grid', chord: { key: 'D', cmdOrCtrl: true } },
  'grid.deleteRows': {
    scope: 'grid',
    chord: { key: 'Delete' },
    mac: { key: 'Backspace', cmdOrCtrl: true },
  },

  'form.submit': { scope: 'form', chord: { key: 'Return', cmdOrCtrl: true } },
  'form.cancel': { scope: 'form', chord: { key: 'Escape' } },
  // Prompt dialogs take two-key chords only: a single key typed elsewhere must never answer or hide
  // one.
  'prompt.deny': { scope: 'prompt', chord: { key: 'Backspace', cmdOrCtrl: true } },
  'prompt.hide': { scope: 'prompt', chord: { key: 'Escape', shift: true } },
  'form.save': { scope: 'form', chord: { key: 'S', cmdOrCtrl: true } },
  'menu.open': { scope: 'view', chord: { key: 'F10', shift: true } },

  'list.moveUp': { scope: 'list', chord: { key: 'ArrowUp', alt: true } },
  'list.moveDown': { scope: 'list', chord: { key: 'ArrowDown', alt: true } },
  'list.moveLeft': { scope: 'list', chord: { key: 'ArrowLeft', alt: true } },
  'list.moveRight': { scope: 'list', chord: { key: 'ArrowRight', alt: true } },

  'editor.suggest': { scope: 'editor', chord: { key: 'Space', ctrl: true } },

  'tree.open': { scope: 'tree', chord: { key: 'Return' } },
  'tree.copyName': { scope: 'tree', chord: { key: 'C', cmdOrCtrl: true } },
  'tree.copyUri': {
    scope: 'tree',
    chord: { key: 'C', shift: true, alt: true },
    mac: { key: 'C', alt: true, cmdOrCtrl: true },
  },
  'tree.rename': { scope: 'tree', chord: { key: 'F2' } },
  'tree.selectAll': { scope: 'tree', chord: { key: 'A', cmdOrCtrl: true } },
  'tree.duplicate': { scope: 'tree', chord: { key: 'D', cmdOrCtrl: true } },
  'tree.delete': {
    scope: 'tree',
    chord: { key: 'Delete' },
    mac: { key: 'Backspace', cmdOrCtrl: true },
  },
} satisfies Record<string, Binding>;

export type ShortcutId = keyof typeof SHORTCUTS;
