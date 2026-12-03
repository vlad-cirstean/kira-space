import type { HttpBodyWire, HttpHeaderWire, HttpResponseWire } from './http';

// Mirrors repos/response_history.go's own historyPerScopeLimit, pinned equal by
// tests/unit/go-ts-vocabulary-parity.spec.ts.
export const HISTORY_PER_SCOPE_LIMIT = 30;

// The list row — no body, ever (List projection never selects snapshot_json).
export interface ResponseHistoryEntry {
  id: string;
  itemId: string | null;
  tabId: string;
  sentAt: string;
  method: string;
  url: string;
  environment: string;
  status: number;
  statusText: string;
  elapsedMs: number;
  bodyBytes: number;
  storedBytes: number;
}

// One entry's full snapshot; `response` is the unmodified HttpResponseWire, the storage flags sit
// beside it.
export interface ResponseHistorySnapshot {
  entry: ResponseHistoryEntry;
  // Stage 1: {{$dynamic}} and non-secret {{name}} substituted, a secret still spelled {{name}},
  // never resolved.
  request: {
    method: string;
    url: string;
    headers: HttpHeaderWire[];
    body: HttpBodyWire;
  };
  response: HttpResponseWire;
  bodyStored: boolean;
  // Stored truncated at the per-entry cap; not response.bodyTruncated, which is about the transfer.
  bodyStorageTruncated: boolean;
  requestBodyStorageTruncated: boolean;
  // Urlencoded/form-data field values were dropped to keep the row within the history budget.
  requestFieldsElided?: boolean;
}
