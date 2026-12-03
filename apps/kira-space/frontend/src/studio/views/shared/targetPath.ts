import { decodePath } from '@shared/domain/tree';
import { useConnectionsStore } from '../../state/connections';

// The view-head breadcrumb prefix of DataView.vue and DocumentView.vue: decode the path, drop the last segment (the target), prepend the connection name, join with ' / '.
export function ancestorPathPrefix(connectionId: string | null, path: string): string {
  if (!connectionId) return '';
  const connectionName = useConnectionsStore().connectionRecord(connectionId)?.name;
  const segments = decodePath(connectionId, path).segments;
  const parts = [connectionName, ...segments.slice(0, -1).map((s) => s.name)].filter(
    (p): p is string => !!p,
  );
  return parts.length ? `${parts.join(' / ')} / ` : '';
}
