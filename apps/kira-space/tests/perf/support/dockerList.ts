import { container } from '../../ui/studio/support/dockerFixture';

const ORIGINS = ['', 'devcontainer', 'testcontainers', 'kind'];

/** `count` containers, two in five grouped by compose project. */
export function containerList(count: number) {
  const grouped = Math.floor(count * 0.4);
  return Array.from({ length: count }, (_, i) => {
    const state = i % 3 === 2 ? 'exited' : 'running';
    const id = `c-${String(i).padStart(4, '0')}`;
    const name = `svc-${String(i).padStart(4, '0')}`;
    if (i < grouped) {
      const project = `proj-${String(Math.floor(i / 5)).padStart(3, '0')}`;
      return container(id, name, state, {
        composeProject: project,
        composeService: `s${i % 5}`,
        origin: 'compose',
        originName: project,
      });
    }
    const origin = ORIGINS[i % ORIGINS.length] ?? '';
    return container(id, name, state, { origin, originName: origin ? 'x' : '' });
  });
}
