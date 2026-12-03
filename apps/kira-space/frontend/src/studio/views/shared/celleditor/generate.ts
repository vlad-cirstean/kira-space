import { CROCKFORD_ALPHABET, crockfordBase32 } from '@shared/domain/mask';
import { newUserUuidV4 } from '@shared/ids';
import type { MessageKey } from '@theme/i18n';
import type { CellFormat } from './formats';

// Four values a developer types by hand; pure, Vue-free, never format-gated. Only "Now" is format-aware (ISO vs epoch
// text differ).

// ULID timestamp: a 48-bit millisecond value in a 50-bit, 10-char Crockford field, MSB-first, left-padded with two
// zero bits: repeated division by 32 prepending each digit does exactly that. Separate from `crockfordBase32`, whose
// trailing-pad branch pads the partial last group at the wrong end (a timestamp four times too large).
function encodeUlidTime(ms: number): string {
  let n = ms;
  let out = '';
  for (let i = 0; i < 10; i++) {
    const mod = n % 32;
    out = CROCKFORD_ALPHABET[mod] + out;
    n = (n - mod) / 32;
  }
  return out;
}

// 48-bit timestamp (10 chars) + 80 random bits (16 chars) = 26 chars, sortable by creation time. The random half is a
// multiple of 5 bits, so `crockfordBase32`'s trailing pad never fires.
function generateUlid(): string {
  const time = encodeUlidTime(Date.now());
  const random = crockfordBase32(crypto.getRandomValues(new Uint8Array(10)));
  return time + random;
}

function generateToken(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
}

function generateNow(format: CellFormat): string {
  const now = Date.now();
  if (format === 'epochSeconds') return String(Math.floor(now / 1000));
  if (format === 'epochMillis') return String(now);
  return new Date(now).toISOString();
}

export interface Generator {
  id: string;
  labelKey: MessageKey;
  hintKey: MessageKey;
  run(format: CellFormat): string;
}

export const GENERATORS: readonly Generator[] = [
  {
    id: 'uuid',
    labelKey: 'studio.cellEditor.generate.uuid.label',
    hintKey: 'studio.cellEditor.generate.uuid.description',
    run: () => newUserUuidV4(),
  },
  {
    id: 'ulid',
    labelKey: 'studio.cellEditor.generate.ulid.label',
    hintKey: 'studio.cellEditor.generate.ulid.description',
    run: generateUlid,
  },
  {
    id: 'token',
    labelKey: 'studio.cellEditor.generate.token.label',
    hintKey: 'studio.cellEditor.generate.token.description',
    run: generateToken,
  },
  {
    id: 'now',
    labelKey: 'common.now.status',
    hintKey: 'studio.cellEditor.generate.now.description',
    run: generateNow,
  },
];
