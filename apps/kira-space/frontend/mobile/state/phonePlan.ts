import type { TimelineBand, TimelineView } from '@ade/board/timeline';

export interface PhoneBand {
  key: number;
  label: string;
  isToday: boolean;
  isPast: boolean;
  dayOff: boolean;
  weekend: boolean;
  overdueCount: number;
  overflowCount: number;
  taskIds: string[];
  /** The desktop band, read by the shared day head. */
  source: TimelineBand;
}

function phoneBand(band: TimelineBand): PhoneBand {
  return {
    key: band.key,
    label: band.label,
    isToday: band.isToday,
    isPast: band.isPast,
    dayOff: band.dayOff,
    weekend: band.weekend,
    overdueCount: band.overdueTaskIds.length,
    overflowCount: band.overflowTaskIds.length,
    taskIds: band.taskIds,
    source: band,
  };
}

/** The desktop Plan's bands in its order; a band with no task is dropped, except Today. */
export function phoneBands(view: TimelineView): PhoneBand[] {
  return view.bands.filter((b) => b.isToday || b.taskIds.length > 0).map(phoneBand);
}
