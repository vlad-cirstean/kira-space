// SQS carries one knob here too (read-only polls only, see SqsStreamFilter); it has no topic/partition/offset concept (`batch` pagination), and kafkaCaps.pagination === 'offsetWindow' gates the filter row in StreamView.vue.
export interface KafkaStreamFilter {
  /** Decimal string (Kafka offsets are int64): starting offset for a fresh browse, applied to every included partition and clamped to its [low, high] watermarks.
   *  A token-continued page ignores it; ignored once `timestampMs` is also set. */
  offset: string | null;
  /** Restrict a fresh browse to these partitions (the rest are excluded, not hidden). Empty means every partition. */
  partitions: number[];
  /** Epoch ms — seeks every included partition's starting offset via the client's
   *  `admin.fetchTopicOffsetsByTimestamp` instead of the low watermark or `offset` above. */
  timestampMs: number | null;
}

export function isEmptyKafkaStreamFilter(filter: KafkaStreamFilter): boolean {
  return filter.offset === null && filter.partitions.length === 0 && filter.timestampMs === null;
}

/** `null` when every field is `null`/empty — mirrors P2's "a no-op filter is dropped" discipline. */
export function encodeKafkaStreamFilter(filter: KafkaStreamFilter): string | null {
  return isEmptyKafkaStreamFilter(filter) ? null : JSON.stringify(filter);
}

export const SQS_MIN_VISIBILITY_TIMEOUT_SECONDS = 1;
export const SQS_MAX_VISIBILITY_TIMEOUT_SECONDS = 43200;
export const SQS_DEFAULT_VISIBILITY_TIMEOUT_SECONDS = 1;

/** How long a read-only SQS poll hides each received message from other consumers. */
export interface SqsStreamFilter {
  visibilityTimeoutSeconds: number;
}

export function encodeSqsStreamFilter(filter: SqsStreamFilter): string {
  return JSON.stringify(filter);
}
