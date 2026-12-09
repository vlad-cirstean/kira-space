// Only the first call in a session (a send that references a dynamic value, or the reference
// dialog's own open) pays the parse.
let generatorPromise: Promise<(name: string) => string | null> | null = null;

async function loadGenerators(): Promise<(name: string) => string | null> {
  const { generate } = await import('./generators');
  // `generate` accepts both spellings (a `$name` via ALIAS_TO_FAKE, and a `fake.` name), so this
  // wrapper needs no branch of its own.
  return (name: string): string | null => generate(name);
}

/** the callback, resolved once per session and reused thereafter. */
export function loadDynamicGenerator(): Promise<(name: string) => string | null> {
  generatorPromise ??= loadGenerators().catch((e: unknown) => {
    generatorPromise = null;
    throw e;
  });
  return generatorPromise;
}
