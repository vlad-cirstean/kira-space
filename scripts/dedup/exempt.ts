/** Exemptions of the duplication audit: path rules shared by the ratchet and candidates. */
import { join } from 'node:path';
import { readJson, TOOL_DIR } from './config';

export interface Exemption {
  id: string;
  kind: 'interface-parallel' | 'path' | 'candidate';
  reason: string;
  paths?: string[];
  members?: string[];
  rule?: string;
}

export function loadExemptions(): Exemption[] {
  return readJson<Exemption[]>(join(TOOL_DIR, 'exemptions.json'));
}

export function globRegExp(glob: string): RegExp {
  const re = glob
    .replace(/[.+^${}()|[\]\\]/g, '\\$&')
    .replace(/\*\*/g, '\0')
    .replace(/\*/g, '[^/]*')
    .replace(/\0/g, '.*');
  return new RegExp(`^${re}$`);
}

/** Path exemptions with their compiled globs. */
export function pathExemptions(
  entries: readonly Exemption[] = loadExemptions(),
): { id: string; res: RegExp[] }[] {
  return entries
    .filter((e) => e.kind === 'path')
    .map((e) => ({ id: e.id, res: (e.paths ?? []).map(globRegExp) }));
}
