import { createAgentSessionsStore } from '@workbench/state/createAgentSessionsStore';
import { control } from '../bridge/control';

// This app's instance of the shared agent-activity store factory, separate from `adeUi` (one concern per store).
// `control` satisfies `AgentSessionsControl` structurally (`terminalAgentSessions`/`onAgentSessions`/`onAgentEvent`).
export const useAgentSessionsStore = createAgentSessionsStore(control);
