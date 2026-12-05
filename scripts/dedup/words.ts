/** Identifier splitter shared by the FTS5 index and the ripgrep arm. */

const STOP = new Set(
  'a an and are as at be by for from has have i in into is it its need of on or that the this to use want with when while we our my me can how do does should would get gets make makes'.split(
    ' ',
  ),
);

/** Lowercase words of an identifier or sentence: camel, `HTTPServer` runs, digits, snake, kebab,
 * dots. */
export function splitWords(text: string): string[] {
  return text
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/([A-Z]+)([A-Z][a-z])/g, '$1 $2')
    .replace(/([A-Za-z])([0-9])/g, '$1 $2')
    .replace(/([0-9])([A-Za-z])/g, '$1 $2')
    .split(/[^A-Za-z0-9]+/)
    .filter(Boolean)
    .map((w) => w.toLowerCase());
}

/** Query words: split, stopwords and single characters dropped, duplicates removed. */
export function queryWords(text: string): string[] {
  return [...new Set(splitWords(text).filter((w) => w.length > 1 && !STOP.has(w)))];
}
