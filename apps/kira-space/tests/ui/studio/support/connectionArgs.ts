import { newConnectionArgs } from './connect';

// The `connections.create` args the dialog sends per engine; colour and connection fields live in
// the file.
export function mongoCreateArgs(name: string) {
  return newConnectionArgs(name, 'mongodb');
}

export function redisCreateArgs(name: string) {
  return newConnectionArgs(name, 'redis');
}

export function postgresCreateArgs(name: string, _color?: string) {
  return newConnectionArgs(name, 'postgres');
}

export function mariadbCreateArgs(name: string) {
  return newConnectionArgs(name, 'mariadb');
}
