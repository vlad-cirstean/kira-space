// The bulk data channel group: result pages travel over the dedicated `engine` stream, never a
// bound call.
export const DATA_OP = {
  read: 'data:read',
  count: 'data:count',
  invalidate: 'data:invalidate',
  preview: 'data:preview',
  mutate: 'data:mutate',
  execute: 'data:execute',
  /** Streams one S3 object's bytes into a local file; the engine writes the file itself. */
  objectDownload: 'data:objectDownload',
  cacheStats: 'cache:stats',
  cacheClear: 'cache:clear',
} as const;

export const PORT_EVENT = { cacheStats: 'cache:stats' } as const;
