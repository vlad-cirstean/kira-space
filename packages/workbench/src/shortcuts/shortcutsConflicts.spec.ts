import { describe, expect, test } from 'bun:test';
import { type Binding, type Chord, SHORTCUTS } from '@shared/domain/shortcuts';

const chordId = (c: Chord): string =>
  [c.key, c.cmdOrCtrl && 'mod', c.ctrl && 'ctrl', c.shift && 'shift', c.alt && 'alt']
    .filter(Boolean)
    .join('+');

function conflicts(platform: 'mac' | 'other'): string[] {
  const seen = new Map<string, { id: string; scope: string }[]>();
  for (const [id, binding] of Object.entries(SHORTCUTS) as [string, Binding][]) {
    const chord = platform === 'mac' ? (binding.mac ?? binding.chord) : binding.chord;
    const key = chordId(chord);
    seen.set(key, [...(seen.get(key) ?? []), { id, scope: binding.scope }]);
  }
  const out: string[] = [];
  for (const [chord, users] of seen) {
    for (let i = 0; i < users.length; i++) {
      for (let j = i + 1; j < users.length; j++) {
        const a = users[i];
        const b = users[j];
        if (a.scope === b.scope || a.scope === 'global' || b.scope === 'global') {
          out.push(`${chord}: ${a.id} (${a.scope}) vs ${b.id} (${b.scope})`);
        }
      }
    }
  }
  return out;
}

// Chords the native menu takes outside the global scope.
const MENU_IDS = new Set(['view.find', 'view.refresh', 'view.run', 'view.runAll', 'view.format']);

describe('SHORTCUTS', () => {
  test('no duplicate chord inside a scope or against global, on either platform', () => {
    expect(conflicts('other')).toEqual([]);
    expect(conflicts('mac')).toEqual([]);
  });

  // macOS and WKWebView claim these chords; literal Control plus a letter is a terminal control key
  // and an emacs key in text fields.
  test('no global or menu chord takes a reserved macOS chord, and none is Control plus a letter', () => {
    const mod = (key: string, extra: Partial<Chord> = {}): Chord => ({
      key,
      cmdOrCtrl: true,
      ...extra,
    });
    const reserved = [
      ...[
        'Q',
        'H',
        'M',
        '`',
        'Space',
        'Tab',
        'C',
        'V',
        'X',
        'Z',
        'A',
        '/',
        'D',
        'L',
        'G',
        'K',
        '[',
        ']',
      ].map((k) => mod(k)),
      mod('H', { alt: true }),
      mod('F', { ctrl: true }),
      ...['Z', 'G', 'K', 'L', 'O', '3', '4', '5'].map((k) => mod(k, { shift: true })),
    ].map(chordId);
    const entries = Object.entries(SHORTCUTS as Record<string, Binding>);
    const globalHits = entries
      .filter(
        ([id, b]) =>
          (b.scope === 'global' || MENU_IDS.has(id)) && reserved.includes(chordId(b.chord)),
      )
      .map(([id]) => id);
    expect(globalHits).toEqual([]);
    const ctrlLetters = entries
      .filter(([, b]) => [b.chord, b.mac].some((c) => c?.ctrl && /^[A-Z]$/.test(c.key)))
      .map(([id]) => id);
    expect(ctrlLetters).toEqual([]);
  });
});
