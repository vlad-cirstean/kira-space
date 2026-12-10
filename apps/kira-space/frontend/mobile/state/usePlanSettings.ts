import type { AdePlanSettings } from '@ade/board/calendar';
import { useQuery } from '@tanstack/vue-query';
import { computed } from 'vue';
import { getPhonePlanSettings } from '../api/planSettings';
import { phoneKey } from './usePhoneStatus';

const planSettingsKey = [...phoneKey, 'planSettings'] as const;

/** The desktop's own defaults, used until the settings load or when they cannot. */
export const DEFAULT_PLAN_SETTINGS: AdePlanSettings = {
  historyDays: 14,
  offDays: [],
  workWeekendDays: [],
  workdayHours: 6,
  spanDayShare: 0.5,
};

/** No push channel carries a settings change: reconnect and refocus refetch it. */
export function usePlanSettings() {
  const query = useQuery({
    queryKey: planSettingsKey,
    queryFn: getPhonePlanSettings,
    refetchOnWindowFocus: 'always',
  });
  const settings = computed<AdePlanSettings>(() => query.data.value ?? DEFAULT_PLAN_SETTINGS);
  return { query, settings };
}
