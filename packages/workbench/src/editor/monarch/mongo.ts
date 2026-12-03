import type { languages } from 'monaco-editor/editor/editor.api.js';

// Port of the old `mongoToken` state machine: the `afterDot` flag (an identifier after `.` is a
// property) becomes the `@property` sub-state, popped to `root` on the next token.
export const mongoMonarchLanguage: languages.IMonarchLanguage = {
  tokenizer: {
    root: [
      [/\/\/.*$/, 'comment'],
      [/'(?:[^'\\]|\\.)*'?/, 'string'],
      [/"(?:[^"\\]|\\.)*"?/, 'string'],
      [/\d+(?:\.\d+)?/, 'number'],
      [/\$[A-Za-z_]\w*/, 'operator'],
      [/\./, { token: 'delimiter', next: '@property' }],
      [/[[\](){}]/, 'delimiter.bracket'],
      [/[,:]/, 'delimiter'],
      [/db\b/, 'keyword'],
      [/[A-Za-z_]\w*/, 'variable'],
      [/\s+/, ''],
    ],
    property: [
      [/[A-Za-z_]\w*/, { token: 'variable.name', next: '@pop' }],
      [/\s+/, ''],
      ['', '', '@pop'],
    ],
  },
};
