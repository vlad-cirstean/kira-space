import { SPINNER_DELAY } from '@theme/timing';

/** Every debounce, poll, tick and feedback duration in ms: one table so the same wait is the
 * same number everywhere. */
export const TIMING = {
  /** Search and filter input. */
  search: 150,
  preview: 250,
  /** Data-grid gutter stays natively sticky this long after the last horizontal scroll event;
   * covers trackpad momentum gaps. */
  gutterUnstick: 150,
  /** UI-state writes. */
  persist: 150,
  /** Notes autosave. */
  autosave: 600,
  tabsSave: 1000,
  /** "Copied" feedback on the copy control. */
  copiedFeedback: 1500,
  /** First-letter type-ahead buffer reset. */
  typeahead: 500,
  /** Live-region clear-then-set gap. */
  reannounce: 100,
  postedStatus: 6000,
  shotSavedStatus: 10_000,
  /** Wait after agent activity before re-reading the files it may have written. */
  fileSettle: 300,
  reviewStamp: 1500,
  /** Longest a terminal move waits for output already sent to reach the source window. */
  terminalMoveSettle: 2000,
  /** Hover info popup delay. */
  hoverInfo: 400,
  pollFast: 5000,
  /** Poll of a state with no push (the phone's Docker summary). */
  pollMedium: 30000,
  pollSlow: 60000,
  /** Mirrors internal/localauth.GraceWindow, fixed not sliding, so editing cannot hold one
   * authentication open; keep in sync by hand. */
  revealGrace: 5 * 60 * 1000,
  /** Hourly refresh (update checks, slow caches). */
  pollHourly: 3_600_000,
  runTick: 200,
  /** Wait before a dropped connection retries. */
  reconnect: 3000,
  /** Failure toasts only past this wait; a refusal within it reopens its dialog. */
  slowOp: 2000,
  /** Loading placeholders show only after this wait, so fast loads do not flash. */
  spinnerDelay: SPINNER_DELAY,
  /** Scroll-position persistence. */
  scrollPersist: 300,
  agentPasteWait: 10000,
  focusSync: 1000,
  clockTick: 1000,
  clockTickSlow: 30000,
  /** Wait after boot before the review and files window chunks load in the background. */
  windowWarm: 3000,
} as const;
