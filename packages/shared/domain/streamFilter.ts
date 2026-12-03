// SQS carries one knob there too (read-only polls only, see SqsStreamFilter); it has no topic/
// partition/offset concept (queue-based, `batch` pagination — kafkaCaps.pagination ===
// 'offsetWindow' is what gates the filter row's visibility in StreamView.vue).
export interface KafkaStreamFilter {
  /** Decimal string — Kafka offsets are int64, too large for a JS `number`. Starting offset for
   *  a *fresh* browse (a token-continued page ignores this — the windows it resumes were already
   *  computed once, per kafka/read.ts), applied to every included partition and clamped into
   *  that partition's own [low, high] watermark range. Ignored once `timestampMs` is also set. */
  offset: string | null;
  /** Restrict a fresh browse to any of these partitions (this topic's other partitions are
   *  excluded from the browse entirely, not merely hidden after the fact). Empty means "every
   *  partition" — task #61 widened this from a single optional partition to a multiselect. */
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
