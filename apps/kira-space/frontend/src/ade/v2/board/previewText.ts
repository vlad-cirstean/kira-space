export function previewPlain(
  parts: readonly { text: string; var: string; value: string }[],
): string {
  return parts.map((p) => (p.var === '' ? p.text : p.value)).join('');
}
