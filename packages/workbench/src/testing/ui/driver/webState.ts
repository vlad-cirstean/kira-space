/** An init script for the web run: grid state the web app shows only as a class, copied to the data
 * attribute the GPUI marks carry, so one assertion reads both. */
export function mirrorGridState(): void {
  const STATES = [
    ['kira-cell-selected', 'data-selected', 'true'],
    ['cell-masked', 'data-masked', 'true'],
    ['pending-edit', 'data-pending', 'true'],
    ['pending-delete', 'data-pending', 'deleted'],
  ] as const;
  const mirror = (element: Element): void => {
    if (!element.classList.contains('slick-cell') && !element.classList.contains('slick-row'))
      return;
    const wanted = new Map<string, string>();
    for (const [name, attr, value] of STATES) {
      if (element.classList.contains(name)) wanted.set(attr, value);
    }
    for (const attr of new Set(STATES.map(([, attr]) => attr))) {
      const value = wanted.get(attr);
      if (value === undefined) element.removeAttribute(attr);
      else if (element.getAttribute(attr) !== value) element.setAttribute(attr, value);
    }
  };
  new MutationObserver((records) => {
    for (const record of records) {
      if (record.type === 'attributes') mirror(record.target as Element);
      for (const node of record.addedNodes) {
        if (!(node instanceof Element)) continue;
        mirror(node);
        for (const found of node.querySelectorAll('.slick-cell, .slick-row')) mirror(found);
      }
    }
  }).observe(document, {
    subtree: true,
    childList: true,
    attributes: true,
    attributeFilter: ['class'],
  });
}
