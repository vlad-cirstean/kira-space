import { ref } from 'vue';

interface TextPromptState {
  title: string;
  value: string;
  resolve: (v: string | null) => void;
}

/** The in-app substitute for window.prompt() (the webview has no native prompt). `open` resolves
 *  the awaited Promise a caller's own trim/empty-check already expects
 *  (`const name = await open(...); if (!name...) return;`), so every call site keeps that exact
 *  shape. Pair with TextPromptDialog.vue, which renders
 *  `prompt.value` and calls `submit`/`cancel`. */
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
