import type { InjectionKey, Ref } from 'vue';
import type { AskItem } from './board/needsYou';

/** What a click on a task question chip does; the desktop shell provides it, the phone does not. */
export interface AskOpener {
  perform(item: AskItem): Promise<void>;
  busy: Readonly<Ref<boolean>>;
}

export const askOpenerKey: InjectionKey<AskOpener> = Symbol('askOpener');
