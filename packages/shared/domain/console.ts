import type { NodePath } from './tree';

export interface ConsoleRequest {
  path: NodePath;
  statements: string[];
}

export const MONGO_CONSOLE_METHODS: readonly string[] = [
  'find',
  'findOne',
  'insertOne',
  'insertMany',
  'updateOne',
  'updateMany',
  'deleteOne',
  'deleteMany',
  'countDocuments',
  'aggregate',
];
