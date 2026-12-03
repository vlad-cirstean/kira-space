type MonarchLanguage = import('monaco-editor').languages.IMonarchLanguage;
type MonarchRule = import('monaco-editor').languages.IMonarchLanguageRule;

// Monaco 0.56.0's TypeScript Monarch has no `@` rule, so a decorator paints `invalid`; reuse Java's
// `annotation`. Shallow clone: `javascript.js` shares TypeScript's tokenizer object.
export function withDecorators(language: MonarchLanguage): MonarchLanguage {
  const common = language.tokenizer?.common;
  if (!common) return language; // upstream restructured the grammar — leave it alone, never throw
  const decoratorRule: MonarchRule = [/@[a-zA-Z_$][\w$]*/, 'annotation'];
  return {
    ...language,
    tokenizer: {
      ...language.tokenizer,
      common: [decoratorRule, ...common],
    },
  };
}
