import { restoreAfterEach } from '@workbench/testing/unit/restoreAfterEach';

// Set before restoreAfterEach snapshots, so the benign default is what gets restored.
export async function benignTabsSave(): Promise<void> {
  const { control } = await import('../../../../frontend/src/bridge/control');
  (control as unknown as { tabsSave: () => Promise<void> }).tabsSave = () => Promise.resolve();
  restoreAfterEach(control);
}
