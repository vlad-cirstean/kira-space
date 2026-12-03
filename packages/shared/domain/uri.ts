import type { ConnectionInput, ConnectionKind } from './connection';
import { FILE_KINDS } from './connection';

export interface ParsedUri {
  scheme: string;
  host: string | null;
  port: number | null;
  database: string | null;
  username: string | null;
  password: string | null;
  params: Record<string, string>;
}

export function parseConnectionUri(uri: string): ParsedUri | null {
  try {
    const url = new URL(uri);
    const scheme = url.protocol.replace(/:$/, '');
    // A malformed escape throws into the catch below: the dialog then stays in URI mode.
    const database = decodeURIComponent(
      url.pathname.startsWith('/') ? url.pathname.slice(1) : url.pathname,
    );
    const params: Record<string, string> = {};
    for (const [key, value] of url.searchParams) params[key] = value;
    return {
      scheme,
      host: url.hostname || null,
      port: url.port ? Number(url.port) : null,
      database: database || null,
      username: url.username ? decodeURIComponent(url.username) : null,
      password: url.password ? decodeURIComponent(url.password) : null,
      params,
    };
  } catch {
    return null;
  }
}

export function formatConnectionUri(input: Omit<ConnectionInput, 'uri' | 'mode'>): string {
  const scheme = input.kind === 'postgres' ? 'postgresql' : input.kind;
  const url = new URL(`${scheme}://placeholder`);
  url.hostname = input.host ?? '';
  if (input.port) url.port = String(input.port);
  if (input.username) url.username = encodeURIComponent(input.username);
  if (input.password) url.password = encodeURIComponent(input.password);
  url.pathname = input.database ? `/${input.database}` : '';
  for (const [key, value] of Object.entries(input.options)) {
    if (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean')
      url.searchParams.set(key, String(value));
  }
  return url.toString();
}

// False for: a scheme other than postgres/mongodb's own, multi-host (comma in the host
// section), a unix-socket path host, or userinfo that would not survive an
// encodeURIComponent round trip. When false, the connection dialog stays in URI mode
// rather than silently dropping information.
export function canRoundTripToFields(parsed: ParsedUri, kind: ConnectionKind): boolean {
  // `sqlite:////abs/path` -> pathname `//abs/path` -> parsed.database `/abs/path`
  // (formatConnectionUri/parseConnectionUri's existing four-slash round trip, F28) — there is no
  // host/port/credential shape to validate for a file kind, only that the path is absolute.
  if (FILE_KINDS.has(kind)) {
    return parsed.scheme === kind && !!parsed.database && parsed.database.startsWith('/');
  }
  if (kind !== 'postgres' && kind !== 'mongodb') return false;
  if (kind === 'postgres' && parsed.scheme !== 'postgres' && parsed.scheme !== 'postgresql')
    return false;
  // mongodb+srv is excluded on purpose: formatConnectionUri only ever emits `mongodb://` (it
  // derives the scheme from `kind`, which can't distinguish +srv), and the backend's
  // buildURIFromFields hardcodes `mongodb://` too, so a +srv connection sent through fields mode
  // and back would silently lose its scheme. Only plain mongodb:// round-trips.
  if (kind === 'mongodb' && parsed.scheme !== 'mongodb') return false;
  if (!parsed.host || parsed.host.includes(',') || parsed.host.startsWith('/')) return false;
  for (const value of [parsed.username, parsed.password]) {
    if (value === null) continue;
    try {
      if (decodeURIComponent(encodeURIComponent(value)) !== value) return false;
    } catch {
      return false;
    }
  }
  return true;
}
