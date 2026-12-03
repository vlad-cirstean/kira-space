import { ref } from 'vue';

interface TextPromptState {
  title: string;
  value: string;
  resolve: (v: string | null) => void;
}

/** In-app window.prompt() (the webview has none): `open` resolves null or the text. Pair with
 * TextPromptDialog.vue. */
export function useTextPrompt() {
  const prompt = ref<TextPromptState | null>(null);

  function open(title: string, initial: string): Promise<string | null> {
    return new Promise((resolve) => {
      // Settle a pending prompt as a cancel first: overwriting `prompt.value` would leave its
      // promise pending forever.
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
