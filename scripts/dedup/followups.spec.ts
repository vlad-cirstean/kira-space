import { expect, test } from 'bun:test';
import { renderPhases, withSection } from './followups';

test('withSection ignores prose mentions and keeps later sections', () => {
  const plan =
    'intro\nsee "## Proposed follow-up phases" above\n\n## 16. A\n\nkeep\n\n## Proposed follow-up phases\n\nold\n\n## 18. B\n\ntail\n';
  const out = withSection(plan, '## Proposed follow-up phases\n\nnew\n');
  expect(out).toContain('## 16. A\n\nkeep');
  expect(out).toContain('new');
  expect(out).not.toContain('old');
  expect(out).toContain('\n## 18. B\n\ntail\n');
  expect(withSection('a\n', '## Proposed follow-up phases\n\nx\n')).toBe(
    'a\n\n## Proposed follow-up phases\n\nx\n',
  );
});

test('withSection applied twice with renderPhases output leaves one heading', () => {
  const section = renderPhases([]);
  const once = withSection('intro\n', section);
  const twice = withSection(once, section);
  expect(twice.match(/^## Proposed follow-up phases$/gm)).toHaveLength(1);
});
