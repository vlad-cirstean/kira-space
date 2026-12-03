import type { SettingsPaneProps as GenericSettingsPaneProps } from '@workbench/lib/settingsPaneProps';
import type { Settings } from '../../state/settingsDomain';

// Prop contract of every settings pane: the `#pane` slot shape plus `active`. `ade` holds the one
// dialog-edited leaf, so it saves with the rest.
type SettingsSections = Pick<
  Settings,
  'appearance' | 'advanced' | 'git' | 'agent' | 'capture' | 'tracking' | 'data' | 'cache' | 'api'
> & {
  ade: Pick<Settings['ade'], 'headlessSettingSources'>;
};

export type SettingsPaneProps = GenericSettingsPaneProps<SettingsSections>;

/** Numeric input text as a draft value: cleared or non-integer input is NaN, never 0 or a fraction
 * (Go decodes into `*int`). */
export function parseIntField(raw: string): number {
  const text = raw.trim();
  return text === '' ? Number.NaN : Number(text);
}
