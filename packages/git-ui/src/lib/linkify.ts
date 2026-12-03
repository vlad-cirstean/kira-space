/** `#123` stays text. A URL is never `<a href>`: Wails has no anchor-click interception and
 * navigated the window away. `onOpenExternal` builds a `<button>`. */
type LinkifiedSegment =
  | { readonly kind: 'text'; readonly text: string }
  | { readonly kind: 'link'; readonly url: string };

const URL_PATTERN = /https?:\/\/[^\s<>"']+/g;

function trimTrailingPunctuation(url: string): string {
  let end = url.length;
  while (end > 0) {
    const ch = url.charAt(end - 1);
    if (ch === '.' || ch === ',' || ch === ';' || ch === ':' || ch === '!' || ch === '?') {
      end--;
      continue;
    }
    if (ch === ')' && !url.slice(0, end - 1).includes('(')) {
      end--;
      continue;
    }
    break;
  }
  return url.slice(0, end);
}

function linkifySegments(text: string): LinkifiedSegment[] {
  const segments: LinkifiedSegment[] = [];
  let lastIndex = 0;
  URL_PATTERN.lastIndex = 0;
  let match: RegExpExecArray | null = URL_PATTERN.exec(text);
  while (match !== null) {
    const start = match.index;
    const url = trimTrailingPunctuation(match[0]);
    if (url.length === 0) {
      match = URL_PATTERN.exec(text);
      continue;
    }
    if (start > lastIndex) segments.push({ kind: 'text', text: text.slice(lastIndex, start) });
    segments.push({ kind: 'link', url });
    lastIndex = start + url.length;
    URL_PATTERN.lastIndex = lastIndex;
    match = URL_PATTERN.exec(text);
  }
  if (lastIndex < text.length) segments.push({ kind: 'text', text: text.slice(lastIndex) });
  return segments;
}

/** Button class for a URL in a commit message; Tailwind scans `.ts` source too. */
const LINKIFY_URL_CLASS = 'bg-transparent border-0 p-0 text-info cursor-pointer hover:underline';

export function appendLinkifiedText(
  parent: HTMLElement,
  text: string,
  onOpenExternal: ((url: string) => void) | undefined,
): void {
  for (const segment of linkifySegments(text)) {
    if (segment.kind === 'text') {
      parent.appendChild(document.createTextNode(segment.text));
      continue;
    }
    if (!onOpenExternal) {
      parent.appendChild(document.createTextNode(segment.url));
      continue;
    }
    const button = document.createElement('button');
    button.type = 'button';
    button.className = LINKIFY_URL_CLASS;
    button.textContent = segment.url;
    button.addEventListener('click', () => onOpenExternal(segment.url));
    parent.appendChild(button);
  }
}
