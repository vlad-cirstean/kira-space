import { z } from 'zod';

// One credential prompt the ADE board or git stream raised, relayed to every window. `source` is
// the caller's label.
export const gitCredentialPromptSchema = /*#__PURE__*/ z.object({
  requestId: z.string(),
  source: z.string(),
  repoLabel: z.string(),
  prompt: z.string(),
  masked: z.boolean(),
});
export type GitCredentialPrompt = z.infer<typeof gitCredentialPromptSchema>;
