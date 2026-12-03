import { ref } from 'vue';

interface TextPromptState {
  title: string;
  value: string;
  resolve: (v: string | null) => void;
}

/** In-app window.prompt() (the webview has none): `open` resolves null or the text, so call
 * sites keep `if (!name) return;`. Pair with TextPromptDialog.vue. */
export function useTextPrompt() {
  const prompt = ref<TextPromptState | null>(null);

  function open(title: string, initial: string): Promise<string | null> {
    return new Promise((resolve) => {
      // A second call before the first settles would otherwise overwrite `prompt.value`,
      // leaving the first caller's promise pending forever. Settle it (as a cancel) first.
      prompt.value?.resolve(null);
      prompt.value = { title, value: initial, resolve };
    });
  }

  function submit(): void {
    if (!prompt.value) return;
    const { value, resolve } = prompt.value;
    prompt.value = null;
    resolve(value);
  }

  function cancel(): void {
    if (!prompt.value) return;
    const { resolve } = prompt.value;
    prompt.value = null;
    resolve(null);
  }

  return { prompt, open, submit, cancel };
}
