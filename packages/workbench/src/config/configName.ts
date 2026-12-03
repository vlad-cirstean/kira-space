export function configName(file: string): string {
  return file.replace(/\.(yaml|yml|md)$/, '');
}
