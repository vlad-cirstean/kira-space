import type { languages } from 'monaco-editor/editor/editor.api.js';

// Port of the old `redisToken` state machine: the first token of each `;`-separated statement is a
// `keyword`, the rest plain. `@rest` is `atCommand: false`; `;` pops to `root`.
export const redisMonarchLanguage: languages.IMonarchLanguage = {
  tokenizer: {
    root: [
      [/;/, 'delimiter'],
      [/'(?:[^'\\]|\\.)*'?/, 'string'],
      [/"(?:[^"\\]|\\.)*"?/, 'string'],
      [/\d+(?:\.\d+)?/, 'number'],
      [/[^\s'";]+/, { token: 'keyword', next: '@rest' }],
      [/\s+/, ''],
    ],
    rest: [
      [/;/, { token: 'delimiter', next: '@pop' }],
      [/'(?:[^'\\]|\\.)*'?/, 'string'],
      [/"(?:[^"\\]|\\.)*"?/, 'string'],
      [/\d+(?:\.\d+)?/, 'number'],
      [/[^\s'";]+/, ''],
      [/\s+/, ''],
    ],
  },
};
