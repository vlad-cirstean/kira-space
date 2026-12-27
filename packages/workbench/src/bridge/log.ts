// The one place frontend code writes to the console (Biome noConsole is off only here).

export function logWarn(scope: string, message: string, err?: unknown): void {
  if (err === undefined) console.warn(`[${scope}] ${message}`);
  else console.warn(`[${scope}] ${message}`, err);
}
