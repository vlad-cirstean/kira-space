import { z } from 'zod';

// What the app can tell the user about where credentials are kept.
export const secretStorageStatusSchema = /*#__PURE__*/ z.object({
  available: z.boolean(),
  backend: /*#__PURE__*/ z.enum(['keychain', 'basic_text', 'unavailable']),
  /** True only for the Linux development fallback. Always false on darwin. */
  insecureFallback: z.boolean(),
  /** One sentence, shown verbatim in the connection dialog; null when `available`. */
  reason: z.string().nullable(),
});
export type SecretStorageStatus = z.infer<typeof secretStorageStatusSchema>;
