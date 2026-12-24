/** A look run starts its side empty: a spec that fails before its `look` leaves no earlier dump to
 * compare. */
import { rm } from 'node:fs/promises';
import { join } from 'node:path';

export default async function lookSetup(): Promise<void> {
  const dir = process.env.KIRA_LOOK;
  if (!dir) return;
  const side = process.env.KIRA_UI_DRIVER === 'gpui' ? 'gpui' : 'web';
  await rm(join(dir, side), { recursive: true, force: true });
}
