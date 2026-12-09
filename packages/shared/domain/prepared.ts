import { z } from 'zod';

// Text an agent prepared for the user to run (apps/kira-space/internal/prepared.Item); the window
// takes it once and opens it unrun in a tab. connectionId and path are for sql only.
export const preparedItemSchema = /*#__PURE__*/ z.object({
  kind: z.enum(['sql', 'curl', 'script']),
  text: z.string(),
  connectionId: z.string(),
  path: z.string(),
});
export type PreparedItem = z.infer<typeof preparedItemSchema>;
