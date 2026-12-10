import { type PhonePlanSettings, phonePlanSettingsSchema } from '@shared/domain/mobile';
import { getJson } from './http';

export async function getPhonePlanSettings(): Promise<PhonePlanSettings> {
  return phonePlanSettingsSchema.parse(await getJson('/api/ade/plan-settings'));
}
