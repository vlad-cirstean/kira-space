import type { TimelineBand, TimelineView } from '@ade/board/timeline';

export interface PhoneBand {
  key: number;
  label: string;
  isToday: boolean;
  isPast: boolean;
  dayOff: boolean;
  weekend: boolean;
  hours: number;
  cap: number;
  /** Hours past the workday cap; 0 when within it. */
  overHours: number;
  overdueCount: number;
  overflowCount: number;
  taskIds: string[];
}

function phoneBand(band: TimelineBand, cap: number): PhoneBand {
  return {
    key: band.key,
    label: band.label,
    isToday: band.isToday,
    isPast: band.isPast,
    dayOff: band.dayOff,
    weekend: band.weekend,
    hours: band.hours,
    cap,
    overHours:
      !band.isLater && band.hours > cap + 0.01 ? Math.round((band.hours - cap) * 10) / 10 : 0,
    overdueCount: band.overdueTaskIds.length,
    overflowCount: band.overflowTaskIds.length,
    taskIds: band.taskIds,
  };
}

/** The desktop Plan's bands in its order; a band with no task is dropped, except Today. */
export function phoneBands(view: TimelineView, cap: number): PhoneBand[] {
  return view.bands.filter((b) => b.isToday || b.taskIds.length > 0).map((b) => phoneBand(b, cap));
}
