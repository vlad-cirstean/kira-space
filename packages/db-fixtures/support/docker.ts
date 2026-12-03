// Dev Docker is Colima, not Docker Desktop. Testcontainers needs `docker context use colima` and
// DOCKER_HOST="unix://$HOME/.colima/default/docker.sock"; this file sets both. Ryuk needs
// TESTCONTAINERS_DOCKER_SOCKET_OVERRIDE=/var/run/docker.sock, the conventional in-container path.

import { execFile, execFileSync } from 'node:child_process';
import { promisify } from 'node:util';

const execFileAsync = promisify(execFile);
const PROBE_TIMEOUT_MS = 5000;

export function resolveDockerHost(): void {
  if (process.env.DOCKER_HOST) return;
  try {
    // Synchronous: runs once at module load, before container work, so no caller must await it.
    const host = execFileSync(
      'docker',
      ['context', 'inspect', '--format', '{{.Endpoints.docker.Host}}'],
      { encoding: 'utf8', timeout: PROBE_TIMEOUT_MS },
    ).trim();
    if (host) {
      process.env.DOCKER_HOST = host;
      if (host.includes('.colima') && !process.env.TESTCONTAINERS_DOCKER_SOCKET_OVERRIDE) {
        process.env.TESTCONTAINERS_DOCKER_SOCKET_OVERRIDE = '/var/run/docker.sock';
      }
    }
  } catch {
    // No `docker` CLI or context: isDockerAvailable() reports it legibly instead of Testcontainers
    // failing cryptically later.
  }
}

resolveDockerHost();

export async function isDockerAvailable(): Promise<boolean> {
  try {
    await execFileAsync('docker', ['info'], { timeout: PROBE_TIMEOUT_MS });
    return true;
  } catch {
    return false;
  }
}

export const DOCKER_UNAVAILABLE_MESSAGE =
  'Docker daemon unreachable — start Colima with `colima start --cpu 4 --memory 6 --disk 40` ' +
  '(not Docker Desktop) and retry.';
