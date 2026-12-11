export interface PickerOption {
  value: string;
  label: string;
  /** Muted text beside the label; searched too. */
  detail?: string;
  /** Second muted line under the label; searched too. */
  subtitle?: string;
  /** Tooltip on the row. */
  tip?: string;
  /** Shows the "Current" badge, and leads an empty-query list. */
  current?: boolean;
  group?: string;
  /** Extra search text. */
  keywords?: readonly string[];
  disabled?: boolean;
  /** Why the option is disabled; shown as a visible line. */
  reason?: string;
  /** Label in the data font (refs, keys, paths). */
  dataFont?: boolean;
  /** Test id suffix when `value` is not test-id safe. */
  testid?: string;
}

export interface PickerGroup {
  id: string;
  label: string;
}

/** Load state and recents every picker passes down. */
export interface PickerStateProps {
  loading?: boolean;
  /** A cached list is refetching: spinner in the search row, rows stay. */
  refreshing?: boolean;
  error?: string | null;
  /** Picks are remembered under this key and lead an empty search. */
  recentKey?: string;
}

/** Trigger props every popover picker passes down. */
export interface PickerTriggerProps {
  disabled?: boolean;
  inline?: boolean;
  size?: 'kira' | 'kira-lg';
  trigger?: 'field' | 'toolbar';
}
