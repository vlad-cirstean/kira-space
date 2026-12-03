import { defineAsyncComponent } from 'vue';

const load = () => import('./AdeNotesEditor.vue');

/** Entry chunk still carries ProseMirror core, StarterKit and the Markdown tokenizer; `AdeNoteBody`
 * renders note HTML with them. */
export const AdeNotesEditor = defineAsyncComponent(load);

export function prefetchNotesEditor(): void {
  void load();
}
