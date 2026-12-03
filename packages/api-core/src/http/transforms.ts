// A closed vocabulary is what makes this safe (an unknown `|`-segment must be recognisably not a
// transform, so parseReference can treat the whole span as a literal name) and what keeps Go/TS
// parity a finite, testable claim.
import { goQueryEscapeLiteral } from './escape';

export const TRANSFORM_NAMES = [
  'base64',
  'base64decode',
  'upper',
  'lower',
  'urlencode',
  'urldecode',
] as const;

export type TransformName = (typeof TRANSFORM_NAMES)[number];

const TRANSFORM_NAME_SET: ReadonlySet<string> = new Set(TRANSFORM_NAMES);

export function isTransformName(name: string): name is TransformName {
  return TRANSFORM_NAME_SET.has(name);
}

// Converting through TextEncoder first is what makes the two agree on every input, not just ASCII
// ones.
function base64Encode(s: string): string | null {
  try {
    const bytes = new TextEncoder().encode(s);
    let binary = '';
    for (const b of bytes) binary += String.fromCharCode(b);
    return btoa(binary);
  } catch {
    return null;
  }
}

function base64Decode(s: string): string | null {
  try {
    const binary = atob(s);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  } catch {
    return null;
  }
}

function urlDecode(s: string): string | null {
  try {
    return decodeURIComponent(s.replace(/\+/g, ' '));
  } catch {
    return null;
  }
}

const TRANSFORMS: Readonly<Record<TransformName, (s: string) => string | null>> = {
  base64: base64Encode,
  base64decode: base64Decode,
  upper: (s) => s.toUpperCase(),
  lower: (s) => s.toLowerCase(),
  urlencode: (s) => goQueryEscapeLiteral(s),
  urldecode: urlDecode,
};

/**
 * Applies `pipeline`'s transforms to `value`, left to right — `{{name | base64 | upper}}` first
 * base64-encodes, then upper-cases the result. Returns `null` the moment any
 * step fails (nothing is emitted half-transformed), rather than a partially-applied string.
 * An empty pipeline returns `value` unchanged.
 */
export function applyPipeline(pipeline: readonly TransformName[], value: string): string | null {
  let out = value;
  for (const name of pipeline) {
    const applied = TRANSFORMS[name](out);
    if (applied === null) return null;
    out = applied;
  }
  return out;
}
