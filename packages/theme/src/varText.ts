/** Fixed copy with substituted values: a string is literal, an object is a variable; `kind:
 * 'branch'` / `'path'` render as a chip in `variant`. */
export type TextPart =
  | string
  | {
      name: string;
      value: string;
      kind?: 'branch' | 'path';
      variant?: 'default' | 'info' | 'warn';
    };
