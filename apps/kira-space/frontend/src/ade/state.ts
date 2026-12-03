import { createAgentSessionsStore } from '@workbench/state/createAgentSessionsStore';
import { control } from '../bridge/control';

// App instance of the shared agent-activity store, apart from `adeUi` (one concern per store).
// `control` fits `AgentSessionsControl` structurally.
export const useAgentSessionsStore = createAgentSessionsStore(control);
