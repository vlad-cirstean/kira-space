import type { TimelineBand, TimelineView } from '@ade/board/timeline';

export interface PhoneBand {
  overdueCount: number;
  taskIds: string[];
  /** The desktop band, read by the shared day head. */
  source: TimelineBand;
}

function phoneBand(band: TimelineBand): PhoneBand {
  return { overdueCount: band.overdueTaskIds.length, taskIds: band.taskIds, source: band };
}

/** The desktop Plan's bands in its order; a band with no task is dropped, except Today. */
export function phoneBands(view: TimelineView): PhoneBand[] {
  return view.bands.filter((b) => b.isToday || b.taskIds.length > 0).map(phoneBand);
}
