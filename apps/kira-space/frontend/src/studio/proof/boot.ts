import { queryClient } from '@workbench/state/queryClient';
import { boardKey } from '../../ade/v2/readQueries';
import { createRefetchGate } from '../../ade/v2/refetchGate';
import { useLayoutStore } from '../../state/layout';
import { pinia } from '../../state/pinia';
import { useSettingsStore } from '../../state/settings';
import { control } from '../bridge/control';
import { useProofWindowStore } from './state';

/**
 * A proof window boots only what it shows: settings, theme, layout, session selection, window
 * registration, plus the ADE board for the task band. No connections,
 * tabs, terminals, MCP, ops or schema.
 */
export async function hydrateProofWindow(): Promise<void> {
  await Promise.all([
    useSettingsStore(pinia).hydrateSettings(),
    useLayoutStore(pinia).hydrateLayout(),
  ]);
  const proofWindow = useProofWindowStore(pinia);
  const { sessionId } = await control.proofWindowTarget();
  proofWindow.selectSession(sessionId);
  proofWindow.active = true;
  const boardGate = createRefetchGate(queryClient, boardKey);
  control.onAdeTaskBoard(() => boardGate.signal());
}
