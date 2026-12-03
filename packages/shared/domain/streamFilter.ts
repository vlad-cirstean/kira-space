// SQS carries one knob here (read-only polls, see SqsStreamFilter); kafkaCaps.pagination ===
// 'offsetWindow' gates the filter row.
export interface KafkaStreamFilter {
  /**
   * Decimal string (Kafka offsets are int64): starting offset of a fresh browse, clamped to each
   * partition's watermarks.
   */
  offset: string | null;
  partitions: number[];
  /**
   * Epoch ms: seeks every included partition's starting offset via
   * `admin.fetchTopicOffsetsByTimestamp`.
   */
  timestampMs: number | null;
}

export function isEmptyKafkaStreamFilter(filter: KafkaStreamFilter): boolean {
  return filter.offset === null && filter.partitions.length === 0 && filter.timestampMs === null;
}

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
