import { z } from 'zod';

export const connectionDdlSchema = /*#__PURE__*/ z.object({
  connectionId: z.string(),
  ddl: z.string(),
  /** ISO timestamp of the last Save; '' for a connection with no saved document (D2: absent
   *  until the user writes one, not an error). */
  updatedAt: z.string(),
});
export type ConnectionDdl = z.infer<typeof connectionDdlSchema>;
