/** `cargo metadata` of the GPUI workspace, through `scripts/cargo.sh` like every cargo call. */
import { join } from 'node:path';
import { ROOT, runCmd } from '../dedup/config';

export const WORKSPACE_DIR = 'apps/kira-space-gpui';

export interface CargoDep {
  name: string;
  /** Null for a normal dependency, else `dev` or `build`. */
  kind: string | null;
  features: string[];
  /** Set for a path dependency, which is another crate of this repo. */
  path?: string;
}

export interface CargoPackage {
  id: string;
  name: string;
  version: string;
  license: string | null;
  manifest_path: string;
  features: Record<string, string[]>;
  metadata: { kira?: { layer?: string } } | null;
  dependencies: CargoDep[];
}

export interface CargoMetadata {
  packages: CargoPackage[];
  workspace_members: string[];
}

const script = join('scripts', 'cargo.sh');

/** `noDeps` lists workspace members only and needs no registry. */
export async function cargoMetadata(noDeps = false): Promise<CargoMetadata> {
  const cmd = ['sh', script, 'metadata', '--locked', '--offline', '--format-version', '1'];
  if (noDeps) cmd.push('--no-deps');
  const read = () => runCmd(cmd, ROOT, { env: process.env });
  let out: string;
  try {
    out = await read();
  } catch {
    // A fresh machine lacks the manifests of the locked crates.
    await runCmd(['sh', script, 'fetch', '--locked'], ROOT, { env: process.env });
    out = await read();
  }
  return JSON.parse(out) as CargoMetadata;
}
